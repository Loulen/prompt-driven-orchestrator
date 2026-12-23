// Keeps a published release true while its Mac archive is missing (lib/platforms.mjs).
//
//   check <dir> <notes>                       no file of the release names an archive <dir> lacks
//   without-mac <dir> <notes> <tag> [previous tag with a Mac archive]
//                                             rewrites the installer and the notes, then checks
//   formula <dir> <tag> <tap formula>         puts the archives of <dir> in the tap's formula

import fs from "node:fs";
import path from "node:path";
import { INSTALLER, installerForLinuxFirst, missingArchives, notesWithoutMac, updatedFormula } from "./lib/platforms.mjs";

const [command, dir, ...args] = process.argv.slice(2);
const read = (file) => fs.readFileSync(file, "utf8");
const inDir = (name) => path.join(dir, name);

function check(notes) {
  const present = fs.readdirSync(dir);
  const installers = present.filter((name) => /^pdo-daemon-installer.*\.sh$/.test(name));
  const files = [...["pdo.rb", "sha256.sum", ...installers].map(inDir), notes];
  const wrong = files.flatMap((file) => missingArchives(read(file), present).map((name) => `${path.basename(file)} names ${name}`));
  if (wrong.length > 0) throw new Error(`the release would name an archive it does not hold: ${wrong.join(", ")}`);
}

const commands = {
  check([notes]) {
    check(notes);
  },
  "without-mac"([notes, tag, previousTag]) {
    fs.writeFileSync(inDir(INSTALLER), installerForLinuxFirst(read(inDir(INSTALLER)), tag.replace(/^v/, ""), previousTag));
    fs.writeFileSync(notes, notesWithoutMac(read(notes)));
    check(notes);
  },
  formula([tag, tapFormula]) {
    const checksums = Object.fromEntries(
      [...read(inDir("sha256.sum")).matchAll(/^([0-9a-f]{64}) \*pdo-daemon-(.+)\.tar\.xz$/gm)].map(([, sha, target]) => [target, sha]),
    );
    const current = fs.existsSync(tapFormula) ? read(tapFormula) : "";
    fs.writeFileSync(tapFormula, updatedFormula(current, read(inDir("pdo.rb")), tag.replace(/^v/, ""), checksums));
  },
};
if (!commands[command]) throw new Error(`unknown command: ${command}`);
commands[command](args);
