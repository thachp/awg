import {useState, type FormEvent} from "react";
import { authClient, useAuth } from "./auth-client";
const query=new URLSearchParams(window.location.search);
const oauthFlow=query.has("sig");
const dashboard=()=>{window.location.assign("/dashboard")};
export function AuthControls(){
 const {isSignedIn,isPending,user}=useAuth();
 return <div className="auth-controls">{isPending?<span className="badge">Checking session…</span>:isSignedIn?<><span className="badge">{user?.name??"Signed in"}</span><button className="button" onClick={()=>void authClient.signOut().then(dashboard)}>Sign out</button></>:<><a className="button" href="/sign-in">Sign in</a><a className="button primary" href="/sign-up">Sign up</a></>}</div>;
}
export default function AuthPage(){
 const path=window.location.pathname;
 const signup=path==="/sign-up", consent=path==="/consent", reset=path==="/reset-password", token=query.get("token");
 const [email,setEmail]=useState(""),[name,setName]=useState(""),[password,setPassword]=useState(""),[message,setMessage]=useState(""),[busy,setBusy]=useState(false);
 const errorMessage="Unable to complete the request. Please check your details and try again.";
 async function submit(ev:FormEvent){ev.preventDefault();setBusy(true);setMessage("");try{
  if(consent){
   const r=await authClient.oauth2.consent({accept:true});if(r.error)throw Error();return;
  }
  if(reset){
   if(token){const r=await authClient.resetPassword({token,newPassword:password});if(r.error)throw Error();setMessage("Password reset. You can sign in.");}
   else {await authClient.requestPasswordReset({email,redirectTo:window.location.origin+"/reset-password"});setMessage("If an account exists, check your email for a reset link.");}return;
  }
  if(signup){const r=await authClient.signUp.email({email,name,password,callbackURL:window.location.origin+"/sign-in"});if(r.error)throw Error();setMessage("Check your email to verify your account, then sign in.");}
  else {const r=await authClient.signIn.email({email,password,callbackURL:window.location.origin+"/dashboard"});if(r.error)throw Error();if(!oauthFlow)dashboard();}
 }catch{setMessage(errorMessage)}finally{setBusy(false);setPassword("")}}
 async function google(){setBusy(true);setMessage("");try{const r=await authClient.signIn.social({provider:"google",callbackURL:window.location.origin+"/dashboard"});if(r.error)throw Error();}catch{setMessage(errorMessage);setBusy(false)}}
 async function deny(){setBusy(true);try{await authClient.oauth2.consent({accept:false});}catch{setMessage(errorMessage)}finally{setBusy(false)}}
 return <main className="auth-page"><a className="brand" href="/"><strong>AWG · A Wellness Guide</strong></a><section className="card"><h1>{consent?"Connect your assistant":reset?"Reset password":signup?"Create your account":"Sign in"}</h1>{consent?<><p>ChatGPT is requesting access to verify your identity and remember the connection. Journal access remains separately controlled in your dashboard.</p><form onSubmit={submit}><button className="button primary" disabled={busy}>Approve connection</button><button type="button" className="button" disabled={busy} onClick={()=>void deny()}>Decline</button></form></>:<><form onSubmit={submit}>{signup&&<label>Name <input autoComplete="name" required value={name} onChange={e=>setName(e.target.value)}/></label>}{(!reset||!token)&&<label>Email <input type="email" autoComplete="email" required value={email} onChange={e=>setEmail(e.target.value)}/></label>}{(!reset||token)&&<label>Password <input autoComplete={signup||reset?"new-password":"current-password"} type="password" minLength={signup||reset?12:undefined} maxLength={128} required value={password} onChange={e=>setPassword(e.target.value)}/></label>}<button className="button primary" disabled={busy}>{reset?"Continue":signup?"Create account":"Sign in"}</button></form>{!reset&&<button className="button" disabled={busy} onClick={()=>void google()}>Continue with Google</button>}{!reset&&<p><a href={signup?"/sign-in":"/sign-up"}>{signup?"Already have an account? Sign in":"Create an account"}</a> · <a href="/reset-password">Forgot password?</a></p>}</>}{message&&<p role="status">{message}</p>}</section><footer><a href="/terms">Terms</a> · <a href="/privacy">Privacy</a></footer></main>;
}
