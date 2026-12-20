// The semver levels of a release (ADR-0095): declared by the changelog fragments
// (fragments.mjs), applied here.

const LEVELS = ["patch", "minor", "major"];

/** `version` raised by `level`, the lower parts reset. */
export function bump(version, level) {
  const parts = /^(\d+)\.(\d+)\.(\d+)$/.exec(version);
  if (!parts) throw new Error(`${version} is not a version (X.Y.Z)`);
  const [major, minor, patch] = parts.slice(1).map(Number);
  switch (level) {
    case "major":
      return `${major + 1}.0.0`;
    case "minor":
      return `${major}.${minor + 1}.0`;
    case "patch":
      return `${major}.${minor}.${patch + 1}`;
    default:
      throw new Error(`unknown level ${level}: patch, minor or major`);
  }
}

export { LEVELS };
