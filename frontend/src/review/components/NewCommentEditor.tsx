import type { ReviewCommentsApi } from "../model/commentsApi";
import type { NewBox } from "../model/openBoxes";
import CommentEditor from "./CommentEditor";

interface Props {
  box: NewBox;
  comments: ReviewCommentsApi;
}

/**
 * The editor of a new comment, on its line or in the « line that changed »
 * group. Give it `key={box.id}`.
 */
export default function NewCommentEditor({ box, comments }: Props) {
  return (
    <CommentEditor
      anchor={box.anchor}
      pair={box.scope}
      boxId={box.id}
      memory={comments.memory}
      // The id of a new comment's box is the key of its half-typed text.
      wipKey={box.id}
      sendDisabledReason={comments.sendDisabledReason}
      sendRefused={comments.sendRefused}
      onSave={(text) => comments.saveNew(box, text)}
      onSend={(text) => comments.sendNew(box, text)}
      onCancel={() => comments.closeBox(box.id)}
    />
  );
}
