"use strict";

const { spawnSync } = require("node:child_process");
const crypto = require("node:crypto");
const fs = require("node:fs");
const https = require("node:https");
const os = require("node:os");
const path = require("node:path");

const pkg = require("../package.json");

const REPO = "zahidzta/azcii";
const MAX_REDIRECTS = 5;

const TARGETS = {
  "darwin-arm64": {
    target: "aarch64-apple-darwin",
    ext: "tar.xz",
    bin: "azcii",
  },
  "darwin-x64": {
    target: "x86_64-apple-darwin",
    ext: "tar.xz",
    bin: "azcii",
  },
  "linux-x64": {
    target: "x86_64-unknown-linux-gnu",
    ext: "tar.xz",
    bin: "azcii",
  },
  "win32-x64": {
    target: "x86_64-pc-windows-msvc",
    ext: "zip",
    bin: "azcii.exe",
  },
};

function getTargetInfo() {
  const key = `${process.platform}-${process.arch}`;
  const info = TARGETS[key];
  if (!info) {
    throw new Error(
      `Unsupported platform/architecture: ${process.platform}/${process.arch}. ` +
        `Supported targets: ${Object.keys(TARGETS).join(", ")}.`
    );
  }
  return info;
}

function downloadBuffer(url, redirectsLeft = MAX_REDIRECTS) {
  return new Promise((resolve, reject) => {
    const req = https.get(
      url,
      { headers: { "User-Agent": `azcii-npm/${pkg.version}` } },
      (res) => {
        const { statusCode, headers } = res;
        if (
          statusCode >= 300 &&
          statusCode < 400 &&
          headers.location &&
          redirectsLeft > 0
        ) {
          res.resume();
          const nextUrl = new URL(headers.location, url).toString();
          resolve(downloadBuffer(nextUrl, redirectsLeft - 1));
          return;
        }
        if (statusCode !== 200) {
          res.resume();
          reject(new Error(`Failed to download ${url}: HTTP ${statusCode}`));
          return;
        }
        const chunks = [];
        res.on("data", (chunk) => chunks.push(chunk));
        res.on("end", () => resolve(Buffer.concat(chunks)));
        res.on("error", reject);
      }
    );
    req.on("error", reject);
  });
}

function verifySha256(buffer, checksumText, assetName) {
  const firstToken = checksumText.trim().split(/\s+/)[0];
  if (!/^[a-fA-F0-9]{64}$/.test(firstToken)) {
    throw new Error(`Invalid SHA-256 checksum file for ${assetName}`);
  }
  const actual = crypto.createHash("sha256").update(buffer).digest("hex");
  if (actual.toLowerCase() !== firstToken.toLowerCase()) {
    throw new Error(
      `SHA-256 mismatch for ${assetName}: expected ${firstToken}, got ${actual}`
    );
  }
}

function extractArchive(archivePath, destDir, ext) {
  const tarResult = spawnSync("tar", ["-xf", archivePath, "-C", destDir], {
    stdio: "pipe",
  });
  if (!tarResult.error && tarResult.status === 0) {
    return;
  }

  if (process.platform === "win32" && ext === "zip") {
    const escapedArchive = archivePath.replace(/'/g, "''");
    const escapedDest = destDir.replace(/'/g, "''");
    const psCmd = `Expand-Archive -LiteralPath '${escapedArchive}' -DestinationPath '${escapedDest}' -Force`;
    const psResult = spawnSync(
      "powershell.exe",
      ["-NoProfile", "-NonInteractive", "-Command", psCmd],
      { stdio: "pipe" }
    );
    if (!psResult.error && psResult.status === 0) {
      return;
    }
    const psErr = psResult.stderr ? psResult.stderr.toString().trim() : "";
    throw new Error(
      `Failed to extract ${archivePath} using tar and Expand-Archive. ${psErr}`
    );
  }

  const tarErr = tarResult.stderr ? tarResult.stderr.toString().trim() : "";
  throw new Error(`Failed to extract ${archivePath} using tar. ${tarErr}`);
}

async function main() {
  const { target, ext, bin } = getTargetInfo();
  const tag = `v${pkg.version}`;
  const assetName = `azcii-${target}.${ext}`;
  const baseUrl = `https://github.com/${REPO}/releases/download/${tag}`;
  const archiveUrl = `${baseUrl}/${assetName}`;
  const checksumUrl = `${archiveUrl}.sha256`;

  const installDir =
    process.env.AZCII_INSTALL_DIR || path.join(__dirname, "..", "vendor");
  fs.mkdirSync(installDir, { recursive: true });

  console.log(`Downloading ${assetName} (${tag})...`);
  const [archiveBuf, checksumBuf] = await Promise.all([
    downloadBuffer(archiveUrl),
    downloadBuffer(checksumUrl),
  ]);

  verifySha256(archiveBuf, checksumBuf.toString("utf8"), assetName);

  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "azcii-npm-"));
  const archivePath = path.join(tmpDir, assetName);

  try {
    fs.writeFileSync(archivePath, archiveBuf);
    extractArchive(archivePath, installDir, ext);

    const binPath = path.join(installDir, bin);
    if (!fs.existsSync(binPath)) {
      throw new Error(`Expected binary ${bin} not found after extraction in ${installDir}`);
    }
    if (process.platform !== "win32") {
      fs.chmodSync(binPath, 0o755);
    }
    console.log(`Installed azcii to ${binPath}`);
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
}

main().catch((err) => {
  console.error(`azcii postinstall failed: ${err.message}`);
  process.exit(1);
});
