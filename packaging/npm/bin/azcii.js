#!/usr/bin/env node
"use strict";

const { spawnSync } = require("node:child_process");
const fs = require("node:fs");
const path = require("node:path");

const binName = process.platform === "win32" ? "azcii.exe" : "azcii";
const installDir = process.env.AZCII_INSTALL_DIR || path.join(__dirname, "..", "vendor");
const binPath = path.join(installDir, binName);

if (!fs.existsSync(binPath)) {
  const installerPath = path.join(__dirname, "..", "scripts", "install.js");
  console.error(
    "azcii binary was not found at " +
      binPath +
      ". Try reinstalling or running: node " +
      installerPath
  );
  process.exit(1);
}

const result = spawnSync(binPath, process.argv.slice(2), {
  stdio: "inherit",
});

if (result.error) {
  console.error("Failed to run azcii:", result.error.message);
  process.exit(1);
}

if (result.signal) {
  process.kill(process.pid, result.signal);
}

process.exit(result.status === null ? 1 : result.status);
