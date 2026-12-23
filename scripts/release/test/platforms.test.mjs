import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { archiveOf, installerForLinuxFirst, MAC, MAC_INSTALLER, missingArchives, notesWithoutMac, readFormula, updatedFormula } from "../lib/platforms.mjs";

const [ARM, INTEL] = ["aarch64-unknown-linux-gnu", "x86_64-unknown-linux-gnu"];
const sha = (digit) => digit.repeat(64);
const DIST = 'class Pdo < Formula\n  desc "PDO"\n  homepage "https://example.test"\n  version "0.0.0"\n  license "Apache-2.0"\nend\n';
const linux = (formula, version, digit) => updatedFormula(formula, DIST, version, { [ARM]: sha(digit), [INTEL]: sha(digit) });
const mac = (formula, version, digit) => updatedFormula(formula, DIST, version, { [MAC]: sha(digit) });
const versions = (formula) => {
  const state = readFormula(formula);
  return [state[INTEL]?.version, state[MAC]?.version];
};
const first = mac(linux("", "1.0.0", "a"), "1.0.0", "a");

test("a Linux publication leaves the Mac on the last version it has an archive for", () => {
  const formula = linux(first, "1.1.0", "b");
  assert.deepEqual(versions(formula), ["1.1.0", "1.0.0"]);
  assert.match(formula, /if OS\.mac\?\n {4}version "1\.0\.0"/);
  assert.match(formula, /if OS\.linux\?\n {4}version "1\.1\.0"/);
});

test("both platforms on one version: the formula names it once", () => {
  const formula = mac(linux(first, "1.1.0", "b"), "1.1.0", "c");
  assert.deepEqual(versions(formula), ["1.1.0", "1.1.0"]);
  assert.equal(formula.match(/version "/g).length, 1);
  assert.equal(readFormula(formula)[MAC].sha256, sha("c"));
});

test("a Mac archive that comes after a newer release moves the Mac only, and never back", () => {
  const two = linux(linux(first, "1.1.0", "b"), "1.10.0", "c");
  assert.deepEqual(versions(mac(two, "1.1.0", "d")), ["1.10.0", "1.1.0"]);
  const newest = mac(two, "1.10.0", "e");
  assert.equal(mac(newest, "1.1.0", "d"), newest);
  assert.equal(linux(newest, "1.1.0", "d"), newest);
});

test("the same publication twice changes nothing", () => {
  const formula = linux(first, "1.1.0", "b");
  assert.equal(linux(formula, "1.1.0", "b"), formula);
});

test("the Linux installer runs the Mac's own on a Mac, or says it is not there and changes nothing", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "installer-"));
  const stub = (name, script) => fs.writeFileSync(path.join(dir, name), `#!/bin/sh\n${script}\n`, { mode: 0o755 });
  const run = (system, curl) => {
    stub("uname", `echo ${system}`);
    stub("curl", curl);
    const input = installerForLinuxFirst("#!/bin/sh\necho linux\n", "1.1.0", "v1.0.0");
    const env = { ...process.env, PATH: `${dir}:${process.env.PATH}` };
    const { status, stdout, stderr } = spawnSync("sh", ["-s", "--", "arg"], { input, env, encoding: "utf8" });
    return { status, stdout, stderr };
  };
  const macInstaller = `case "$*" in */v1.1.0/${MAC_INSTALLER}) echo 'echo "mac $1"; exit 3' ;; *) exit 22 ;; esac`;
  assert.deepEqual(run("Linux", "exit 9"), { status: 0, stdout: "linux\n", stderr: "" });
  assert.deepEqual(run("Darwin", macInstaller), { status: 3, stdout: "mac arg\n", stderr: "" });
  const none = run("Darwin", "exit 22");
  assert.deepEqual([none.status, none.stdout], [1, ""]);
  assert.match(none.stderr, /no Mac archive yet/);
  assert.match(none.stderr, /releases\/download\/v1\.0\.0\/pdo-daemon-installer\.sh/);
  fs.rmSync(dir, { recursive: true });
});

test("the notes say that the Mac archive is to come", () => {
  assert.equal(notesWithoutMac("Notes\n\n"), "Notes\n\nThe Mac archive is still being built. It joins this release when it is ready.\n");
});

test("the guard names the archives that are not there", () => {
  const text = `x ${archiveOf(MAC)} y ${archiveOf(ARM)} ${archiveOf(MAC)}.sha256`;
  assert.deepEqual(missingArchives(text, [archiveOf(ARM)]), [archiveOf(MAC)]);
});
