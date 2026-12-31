import { betterAuth, type BetterAuthOptions } from "better-auth";
import { jwt } from "better-auth/plugins";
import { passkey } from "@better-auth/passkey";
import { oauthProvider } from "@better-auth/oauth-provider";
import { cimd } from "@better-auth/cimd";
import { createLocalJWKSet, jwtVerify, type JSONWebKeySet } from "jose";
import { CHATGPT_JWKS } from "./chatgpt-client-keys.ts";

export const CHATGPT = "https://chatgpt.com/oauth/client.json";
export const CALLBACK = "https://chatgpt.com/connector_platform_oauth_redirect";
export const MCP_PATHS = ["/mcp", "/mcp/journal", "/mcp/journal-v2", "/mcp/connection-check"] as const;
export type AuthConfig = {
  origin: string; secret: string; database: NonNullable<BetterAuthOptions["database"]>;
  google?: {clientId: string;clientSecret: string};
  clientJwks?: JSONWebKeySet; // injected only in isolated tests, never a runtime binding
  deliver: (email: string, kind: "verify" | "reset", url: string) => Promise<void>;
};
export function originAllowed(value: string) {
  const url = new URL(value);
  return url.origin === value && (url.protocol === "https:" || (url.protocol === "http:" && ["localhost", "127.0.0.1"].includes(url.hostname)));
}
// Only this reviewed ChatGPT public client can resolve. No network fetch of arbitrary
// OAuth metadata or JWKS URLs (including redirects or DNS-controlled destinations).
// Match the published default private_key_jwt method. Pin only official public
// signing keys, avoiding arbitrary JWKS fetches and DNS/redirect risk.
// S256 PKCE remains mandatory; exact callback; no client-credentials or arbitrary clients.
export async function pinnedClientMetadata(input: RequestInfo | URL, keys: JSONWebKeySet = CHATGPT_JWKS): Promise<Response> {
  const url = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
  if (url !== CHATGPT) return new Response(null, {status: 404});
  return Response.json({
    client_id: CHATGPT, client_name: "ChatGPT", client_uri: "https://chatgpt.com/",
    redirect_uris: [CALLBACK], token_endpoint_auth_method: "private_key_jwt", jwks: keys,
    token_endpoint_auth_signing_alg: "RS256",
    grant_types: ["authorization_code", "refresh_token"], response_types: ["code"]
  }, {headers: {"cache-control":"max-age=300"}});
}
export function makeAuth(c: AuthConfig) {
  if (!originAllowed(c.origin) || c.secret.length < 32) throw Error("Invalid auth configuration");
  const issuer = c.origin + "/api/auth";
  const resources = MCP_PATHS.map(path => ({identifier: c.origin + path, allowedScopes: ["openid", "offline_access"], accessTokenTtl: 300}));
  return betterAuth({
    appName: "A Wellness Guide", baseURL: c.origin, basePath: "/api/auth", secret: c.secret,
    database: c.database, trustedOrigins: [c.origin], disabledPaths: ["/token"],
    advanced: {
      useSecureCookies: c.origin.startsWith("https:"),
      ipAddress: {ipAddressHeaders: ["cf-connecting-ip"]},
      database: {generateId: ({model}) => (model === "user" ? "ba_" : "") + crypto.randomUUID().replaceAll("-", "")}
    },
    account: {accountLinking: {enabled: false}, encryptOAuthTokens: true},
    session: {expiresIn: 60*60*24*7, updateAge: 60*60*24, cookieCache: {enabled: false}},
    rateLimit: {enabled: true, storage: "database", window: 60, max: 30},
    emailAndPassword: {enabled: true, requireEmailVerification: true, minPasswordLength: 12, maxPasswordLength: 128,
      revokeSessionsOnPasswordReset: true, sendResetPassword: async ({user,url}) => c.deliver(user.email,"reset",url)},
    emailVerification: {sendOnSignUp: true, autoSignInAfterVerification: false,
      sendVerificationEmail: async ({user,url}) => c.deliver(user.email,"verify",url)},
    socialProviders: c.google ? {google: c.google} : {},
    plugins: [
      passkey({rpID:new URL(c.origin).hostname,rpName:"A Wellness Guide",origin:c.origin,registration:{requireSession:true},authenticatorSelection:{residentKey:"required",userVerification:"required"}}),
      jwt({jwks: {keyPairConfig: {alg: "RS256", modulusLength: 2048}}, jwt:{issuer}, disableSettingJwtHeader:true}),
      oauthProvider({loginPage:"/sign-in", consentPage:"/consent",
        scopes:["openid","offline_access"], resources,
        clientRegistrationDefaultResources: resources.map(x=>x.identifier),
        clientRegistrationDefaultScopes:["openid","offline_access"],
        allowDynamicClientRegistration:false, allowUnauthenticatedClientRegistration:false,
        accessTokenExpiresIn:300, refreshTokenExpiresIn:60*60*24*30}),
      cimd({metadataProfile:"mcp-2026-07-28", fetchClientMetadataResource: input => pinnedClientMetadata(input, c.clientJwks),
        isMetadataDocumentUrlAllowed: url => url === CHATGPT})
    ]
  });
}
export type Auth = ReturnType<typeof makeAuth>;
export type Identity = {sub: string; client_id?:string; scope?:string};
export function validNewActor(id: unknown): id is string {
  return typeof id === "string" && /^ba_[a-f0-9]{32}$/.test(id);
}
export async function verifyOAuth(auth: Auth, token: string, origin: string, path: string): Promise<Identity | null> {
  if (!MCP_PATHS.some(p => p === path) || token.length > 16384) return null;
  try {
    const keys = await auth.api.getJwks();
    const {payload,protectedHeader} = await jwtVerify(token, createLocalJWKSet(keys as Parameters<typeof createLocalJWKSet>[0]), {
      issuer: origin+"/api/auth", audience: origin+path, algorithms:["RS256"], typ:"at+jwt",
      requiredClaims:["iss","aud","sub","exp","iat","client_id","scope"]
    });
    if (protectedHeader.typ !== "at+jwt" || !validNewActor(payload.sub) ||
      (payload.aud !== origin+path && !(Array.isArray(payload.aud)&&payload.aud.includes(origin+path)&&payload.aud.every(a=>a===origin+path||a===origin+"/api/auth/oauth2/userinfo"))) ||
      payload.client_id !== CHATGPT || typeof payload.scope !== "string" || !payload.scope.split(" ").includes("openid")) return null;
    return {sub:payload.sub,client_id:CHATGPT,scope:payload.scope};
  } catch {return null;}
}
export async function verifyBrowser(auth: Auth, headers: Headers): Promise<Identity | null> {
  const data = await auth.api.getSession({headers});
  if (!data?.user.emailVerified || !validNewActor(data.user.id)) return null;
  return {sub:data.user.id};
}
