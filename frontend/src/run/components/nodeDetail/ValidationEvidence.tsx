import type { NodeState } from "../../../shared/generated/NodeState";

/**
 * Why a node's outputs were refused, one line each: its frontmatter violations,
 * then its missing outputs (#490). Nothing when the node carries neither.
 */
export default function ValidationEvidence({ node }: { node: NodeState }) {
  return (
    <>
      {node.frontmatter_violations && node.frontmatter_violations.length > 0 && (
        <ul className="ri-banner__list" data-testid="frontmatter-violation-list">
          {node.frontmatter_violations.map((v, i) => (
            <li key={i}>
              {v.port}.{v.field}: {v.reason}
            </li>
          ))}
        </ul>
      )}
      {/* #490: a `script` node failing on a MISSING output used to paint the
          banner with an empty list. */}
      {node.missing_outputs && node.missing_outputs.length > 0 && (
        <ul className="ri-banner__list" data-testid="missing-output-list">
          {node.missing_outputs.map((m) => (
            <li key={m}>Missing outputs: {m}</li>
          ))}
        </ul>
      )}
    </>
  );
}
