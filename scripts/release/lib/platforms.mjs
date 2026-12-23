// A release is published for Linux first, its Mac archive joins it when it is built
// (release-mac.yml). Nothing published may name an archive that is not there yet: these
// functions keep the installer, the notes and the Homebrew formula true in between.

export const MAC = "aarch64-apple-darwin";
const LINUX = ["aarch64-unknown-linux-gnu", "x86_64-unknown-linux-gnu"];
const REPO = "https://github.com/Loulen/prompt-driven-orchestrator";

export const archiveOf = (target) => `pdo-daemon-${target}.tar.xz`;
const urlOf = (target, version) => `${REPO}/releases/download/v${version}/${archiveOf(target)}`;

const isNewer = (a, b) => {
  const [x, y] = [a, b].map((v) => v.split(".").map(Number));
  const i = x.findIndex((n, at) => n !== y[at]);
  return i !== -1 && x[i] > y[i];
};

/** The archives `text` names and `present` does not hold. */
export function missingArchives(text, present) {
  const named = new Set(text.match(/pdo-daemon-[a-z0-9_]+-[a-z0-9-]+\.tar\.xz/g) ?? []);
  return [...named].filter((name) => !present.includes(name)).sort();
}

/** The installer of a release whose Mac archive is not there: a Mac is told so, and nothing changes on it. */
export function installerWithoutMac(installer, version, previousTag) {
  const [shebang, ...rest] = installer.split("\n");
  if (!shebang.startsWith("#!")) throw new Error("the installer does not start with a shebang");
  const previous = previousTag
    ? [
        `    echo "Try again later, or install PDO ${previousTag.replace(/^v/, "")} now:"`,
        `    echo "  curl --proto '=https' --tlsv1.2 -LsSf ${REPO}/releases/download/${previousTag}/pdo-daemon-installer.sh | sh"`,
      ]
    : ['    echo "Try again later."'];
  const notice = [
    'if [ "$(uname -s)" = Darwin ]; then',
    "  {",
    `    echo "PDO ${version} has no Mac archive yet: it is still being built. Nothing was changed on this Mac."`,
    ...previous,
    "  } >&2",
    "  exit 1",
    "fi",
  ];
  return [shebang, ...notice, ...rest].join("\n");
}

/** The notes of a release whose Mac archive is not there. */
export const notesWithoutMac = (notes) =>
  `${notes.trimEnd()}\n\nThe Mac archive is still being built. It joins this release when it is ready.\n`;

/** What a formula installs: per target, a version and a checksum. */
export function readFormula(formula) {
  const entry = /releases\/download\/v([\d.]+)\/pdo-daemon-([a-z0-9_-]+)\.tar\.xz"\s+sha256 "([0-9a-f]{64})"/g;
  return Object.fromEntries([...formula.matchAll(entry)].map(([, version, target, sha256]) => [target, { version, sha256 }]));
}

/**
 * The tap's formula once `version` is published for the targets of `checksums`. Each
 * platform keeps the newest version it has an archive for: a Mac archive that arrives
 * after a newer release never takes a platform back.
 */
export function updatedFormula(current, distFormula, version, checksums) {
  const state = readFormula(current);
  for (const [target, sha256] of Object.entries(checksums)) {
    if (!state[target] || !isNewer(state[target].version, version)) state[target] = { version, sha256 };
  }
  return render(state, distFormula);
}

function render(state, distFormula) {
  const field = (name) => {
    const line = distFormula.match(new RegExp(`^  ${name} ".*"$`, "m"));
    if (!line) throw new Error(`dist's formula has no ${name}`);
    return line[0];
  };
  const [arm, intel] = LINUX.map((target) => state[target]);
  if (!arm || arm.version !== intel?.version) throw new Error("the two Linux archives are not of the same version");
  const mac = state[MAC];
  const oneVersion = !mac || mac.version === arm.version;
  const cpu = (name, target) => [
    `    if Hardware::CPU.${name}?`,
    `      url "${urlOf(target, state[target].version)}"`,
    `      sha256 "${state[target].sha256}"`,
    "    end",
  ];
  const os = (name, version, blocks) => [
    `  if OS.${name}?`,
    ...(oneVersion ? [] : [`    version "${version}"`]),
    ...blocks,
    "  end",
  ];
  return [
    "class Pdo < Formula",
    field("desc"),
    field("homepage"),
    ...(oneVersion ? [`  version "${arm.version}"`] : []),
    ...(mac ? os("mac", mac.version, cpu("arm", MAC)) : []),
    ...os("linux", arm.version, [...cpu("arm", LINUX[0]), ...cpu("intel", LINUX[1])]),
    field("license"),
    "",
    "  def install",
    '    bin.install "pdo"',
    "  end",
    "end",
    "",
  ].join("\n");
}
