#!/usr/bin/env node
"use strict";

// Supply-chain clean binary launcher for RouteLoom (zero postinstall scripts, zero network downloads).
const { spawnSync } = require("node:child_process");
const path = require("node:path");

const PLATFORM_PACKAGES = {
  "darwin-arm64": { pkg: "@routeloom/cli-darwin-arm64", bin: "routeloom" },
  "darwin-x64": { pkg: "@routeloom/cli-darwin-x64", bin: "routeloom" },
  "linux-x64": { pkg: "@routeloom/cli-linux-x64-gnu", bin: "routeloom" },
  "linux-arm64": { pkg: "@routeloom/cli-linux-arm64-gnu", bin: "routeloom" },
  "win32-x64": { pkg: "@routeloom/cli-win32-x64-msvc", bin: "routeloom.exe" },
};

function resolveBinary() {
  const key = `${process.platform}-${process.arch}`;
  const target = PLATFORM_PACKAGES[key];

  if (!target) {
    process.stderr.write(
      `routeloom: plateforme non prise en charge (${process.platform}/${process.arch}).\n` +
        `Plateformes précompilées : ${Object.keys(PLATFORM_PACKAGES).join(", ")}.\n` +
        `Alternative : compilez localement avec 'cargo install --locked --git https://github.com/samuelalcaraz2006-droid/routeloom routeloom-cli'.\n`
    );
    process.exit(1);
  }

  let pkgJsonPath;
  try {
    pkgJsonPath = require.resolve(`${target.pkg}/package.json`);
  } catch {
    process.stderr.write(
      `routeloom: binaire optionnel introuvable (${target.pkg}) pour ${key}.\n` +
        `Causes fréquentes : installation avec '--no-optional' / '--omit=optional' ou environnement hors-ligne sans le tarball de la plateforme.\n` +
        `Solutions :\n` +
        `  1. Réinstallez sans '--omit=optional' (ex: npx routeloom).\n` +
        `  2. Utilisez Homebrew (voir docs/DISTRIBUTION.md).\n` +
        `  3. Compilez depuis les sources : cargo install --locked --git https://github.com/samuelalcaraz2006-droid/routeloom routeloom-cli\n`
    );
    process.exit(1);
  }

  return path.join(path.dirname(pkgJsonPath), "bin", target.bin);
}

const binaryPath = resolveBinary();
const result = spawnSync(binaryPath, process.argv.slice(2), {
  stdio: "inherit",
  env: process.env,
});

if (result.error) {
  process.stderr.write(
    `routeloom: échec d'exécution du binaire '${binaryPath}' : ${result.error.message}\n`
  );
  process.exit(1);
}

if (result.signal) {
  process.kill(process.pid, result.signal);
}

process.exit(result.status ?? 1);
