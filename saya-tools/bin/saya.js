#!/usr/bin/env node
// The `saya` command (@saya/tools). `saya help` says what it does; cli.js does it.
import { main } from "../cli.js";

const code = await main(process.argv.slice(2));
// A server keeps the process alive; anything else ends with its code.
if (code !== 0) process.exit(code);
