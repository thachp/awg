import { DatabaseSync } from "node:sqlite";
import {getMigrations} from "better-auth/db/migration";
import {makeAuth} from "../src/auth.ts";
const db=new DatabaseSync(":memory:");
const auth=makeAuth({origin:"http://localhost:8787",secret:"schema-generation-only-32-byte-secret",database:db,deliver:async()=>{throw Error("Forbidden")}});
const plan=await getMigrations(auth.options);
console.log(await plan.compileMigrations());
db.close();
