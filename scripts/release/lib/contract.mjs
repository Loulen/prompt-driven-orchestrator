// The Version de contrat (CORE-458) as the scripts see it: the paths of the
// wire and UI surface, the number in `contract.rs`, and the trailer by which a
// change of the surface says the contract did not move:
//   Contract: unchanged (<why>)
// `make test` refuses a change of the surface that does neither (scripts/gates).

export const CONTRACT_PATHS = [
  "crates/pdo-extension-api/src/",
  "crates/pdo-extension-kit/src/",
  "frontend/src/shared/extensions/",
  "frontend/public/shared/",
];

const CONTRACT_FILE = "crates/pdo-extension-api/src/contract.rs";

/** `{ major, minor }` from the text of `contract.rs`. */
export function readContract(text) {
  const major = /^pub const CONTRACT_MAJOR: u32 = (\d+);$/m.exec(text);
  const minor = /^pub const CONTRACT_MINOR: u32 = (\d+);$/m.exec(text);
  if (!major || !minor) throw new Error(`${CONTRACT_FILE}: no CONTRACT_MAJOR / CONTRACT_MINOR line`);
  return { major: Number(major[1]), minor: Number(minor[1]) };
}

export const UNCHANGED = /^Contract: unchanged \(.+\)\s*$/m;

export { CONTRACT_FILE };
