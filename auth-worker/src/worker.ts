import {WorkerEntrypoint} from "cloudflare:workers";
import {makeAuth,verifyBrowser,verifyOAuth,validNewActor,CHATGPT,CLAUDE,CLAUDE_CONFIDENTIAL} from "./auth";
import type {Identity} from "./auth";
type Env = {AUTH_DB:D1Database;BETTER_AUTH_SECRET:string;GOOGLE_CLIENT_ID?:string;GOOGLE_CLIENT_SECRET?:string;AUTH_ORIGIN:string;AUTH_EMAIL?:SendEmail;AUTH_FROM?:string;AUTH_ALLOW_NEW_ACCOUNTS?:string};
const json=(body:unknown,status=200)=>Response.json(body,{status,headers:{"cache-control":"no-store","x-content-type-options":"nosniff"}});
function authFor(env:Env) {
  return makeAuth({origin:env.AUTH_ORIGIN,secret:env.BETTER_AUTH_SECRET,database:env.AUTH_DB,
    google:env.GOOGLE_CLIENT_ID&&env.GOOGLE_CLIENT_SECRET?{clientId:env.GOOGLE_CLIENT_ID,clientSecret:env.GOOGLE_CLIENT_SECRET}:undefined,
    deliver:async(email,kind,url)=>{
      if (!env.AUTH_EMAIL || !env.AUTH_FROM || new URL(url).origin!==env.AUTH_ORIGIN) throw Error("Authentication email unavailable");
      await env.AUTH_EMAIL.send({from:env.AUTH_FROM,to:email,subject:kind==="verify"?"Verify your AWG email":"Reset your AWG password",text:kind==="verify"?"Verify your email: "+url:"Reset your password: "+url});
    }});
}
// Only AWG's private Worker service binding may forward /internal/verify;
// the Rust public router never forwards this path. The auth worker must not
// have workers.dev access or a public host/route. Do not expose arbitrary DB IDs.
async function mapIdentity(env:Env, identity:Identity|null){
  if (!identity || !validNewActor(identity.sub)) return null;
  const account=await env.AUTH_DB.prepare('SELECT "emailVerified" AS verified FROM "user" WHERE id=?1').bind(identity.sub).first<{verified:number}>();
  if (!account || account.verified !== 1) return null;
  const map=await env.AUTH_DB.prepare("SELECT actor FROM awg_identity_map WHERE better_auth_id=?1").bind(identity.sub).first<{actor:string}>();
  if (map && /^user_[A-Za-z0-9_]{1,123}$/.test(map.actor)) return {...identity,sub:map.actor};
  if (env.AUTH_ALLOW_NEW_ACCOUNTS==="true") return identity;
  return null; // staged migration fails closed until legacy identity linking is proven.
}
export default {
 async fetch(request:Request,env:Env):Promise<Response>{
   try{
     const url=new URL(request.url); const auth=authFor(env);
     if(url.origin!==env.AUTH_ORIGIN) return json({error:"Invalid host"},400);
     if (["/api/auth/passkey/generate-register-options","/api/auth/passkey/verify-registration"].includes(url.pathname) && !await verifyBrowser(auth,request.headers)) return json({error:"Verified account required"},401);
     // Reconnects must run AWG onboarding, even when Better Auth has an
     // older OAuth identity consent. Only interactive authorization requests
     // for reviewed private clients are affected; refresh and token exchange
     // remain unchanged. Better Auth still validates the exact redirect and PKCE.
     if(request.method==="GET" && url.pathname==="/api/auth/oauth2/authorize" &&
       url.searchParams.getAll("client_id").length===1 &&
       [CHATGPT,CLAUDE,CLAUDE_CONFIDENTIAL].includes(url.searchParams.get("client_id")??"") &&
       url.searchParams.getAll("prompt").length<=1){
       const prompts=(url.searchParams.get("prompt")??"").split(/\s+/).filter(Boolean);
       if(!prompts.includes("none")&&!prompts.includes("consent")){
         url.searchParams.set("prompt",[...prompts,"consent"].join(" "));
         return auth.handler(new Request(url,request));
       }
     }
     if(url.pathname.startsWith("/api/auth/")||url.pathname==="/.well-known/oauth-authorization-server/api/auth") return auth.handler(request);
     return json({error:"Not found"},404);
   } catch {return json({error:"Identity service unavailable"},503);}
 }
};

// Named service-binding entrypoint; not addressable through public Worker routes.
export class VerifyIdentity extends WorkerEntrypoint<Env> {
  async fetch(request:Request):Promise<Response>{
    const env=this.env;
    try { const url=new URL(request.url);const auth=authFor(env);
     if(url.origin===env.AUTH_ORIGIN && url.pathname==="/internal/verify" && request.method==="GET"){
       const path=request.headers.get("x-awg-resource");
       let result:Identity|null;
       if(path){
         const token=request.headers.get("authorization");
         result=token?.startsWith("Bearer ")?await verifyOAuth(auth,token.slice(7),env.AUTH_ORIGIN,path):null;
       } else {
         result=await verifyBrowser(auth,new Headers({cookie:request.headers.get("cookie")??""}));
       }
       const mapped=await mapIdentity(env,result);
       return mapped?json(mapped):json({error:"Identity not authorized"},401);
     }
      return json({error:"Not found"},404);
    } catch {return json({error:"Identity service unavailable"},503);}
  }
}
