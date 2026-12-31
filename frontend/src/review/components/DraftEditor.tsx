import type { ReviewCommentsApi } from "../model/commentsApi";
import { wipKey } from "../model/drafts";
import type { ReviewDraft } from "../model/drafts";
import CommentEditor from "./CommentEditor";

interface Props {
  runId: string;
  draft: ReviewDraft;
  comments: ReviewCommentsApi;
}

/**
 * The editor of an existing draft, on its line or in the « line that changed »
 * group. The page keeps the text on screen (CORE-703), which every sending of
 * this draft takes: « Send now » here, « Send all » from the bar. Give it
 * `key={draft.key}`.
 */
export default function DraftEditor({ runId, draft, comments }: Props) {
  return (
    <CommentEditor
      anchor={draft}
      pair={draft}
      initial={draft.text}
      boxId={draft.key}
      memory={comments.memory}
      wipKey={wipKey(runId, draft, draft)}
      sendDisabledReason={comments.sendDisabledReason}
      sendRefused={comments.sendRefused}
      onSave={(text) => comments.updateDraft(draft.key, text)}
      onSend={() => comments.sendDraft(draft.key)}
      onCancel={() => comments.closeBox(draft.key)}
    />
  );
}
