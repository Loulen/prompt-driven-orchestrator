/** What a tool call reads once its iteration ended before it returned: the
 *  same words in the Transcript tab, the Conversation and the Mode Chat. */
export default function NoResult() {
  return (
    <span className="ri-tx__st" title="The session ended before this call returned">
      no result
    </span>
  );
}
