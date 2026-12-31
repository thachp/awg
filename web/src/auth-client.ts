import { createAuthClient } from "better-auth/react";
import { oauthProviderClient } from "@better-auth/oauth-provider/client";
export const authClient=createAuthClient({plugins:[oauthProviderClient()]});
export function useAuth(){const session=authClient.useSession();return {isSignedIn:!!session.data?.user, isPending:session.isPending, user:session.data?.user}}
