import assert from "node:assert/strict";
import { test } from "node:test";
import { archiveOf, installerWithoutMac, MAC, missingArchives, notesWithoutMac, readFormula, updatedFormula } from "../lib/platforms.mjs";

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

test("an installer without the Mac tells a Mac what to do, and keeps the rest", () => {
  const installer = installerWithoutMac("#!/bin/sh\necho install\n", "1.1.0", "v1.0.0");
  assert.match(installer, /^#!\/bin\/sh\nif \[ "\$\(uname -s\)" = Darwin \]; then/);
  assert.match(installer, /releases\/download\/v1\.0\.0\/pdo-daemon-installer\.sh/);
  assert.match(installer, /exit 1\nfi\necho install\n$/);
  assert.doesNotMatch(installerWithoutMac("#!/bin/sh\n", "1.0.0", ""), /download/);
});

test("the notes say that the Mac archive is to come", () => {
  assert.equal(notesWithoutMac("Notes\n\n"), "Notes\n\nThe Mac archive is still being built. It joins this release when it is ready.\n");
});

test("the guard names the archives that are not there", () => {
  const text = `x ${archiveOf(MAC)} y ${archiveOf(ARM)} ${archiveOf(MAC)}.sha256`;
  assert.deepEqual(missingArchives(text, [archiveOf(ARM)]), [archiveOf(MAC)]);
});
