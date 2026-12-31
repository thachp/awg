import { createAuthClient } from "better-auth/react";
import { oauthProviderClient } from "@better-auth/oauth-provider/client";
import { passkeyClient } from "@better-auth/passkey/client";
export const authClient=createAuthClient({plugins:[oauthProviderClient(),passkeyClient()]});
export function useAuth(){const session=authClient.useSession();return {isSignedIn:!!session.data?.user, isPending:session.isPending, user:session.data?.user}}
