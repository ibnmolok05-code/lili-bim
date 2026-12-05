#!/usr/bin/env node
// Kept so an app workflow that calls tools/sync-lili-interop.mjs keeps working. There is one
// implementation, tools/sync-crate.mjs, and this file only forwards to it.
import './sync-crate.mjs';
