import { useState } from "react";
import { Banner, Button, Field, Modal, TextInput, usePending } from "../../../shared/ui/kit";
import type { SourceView } from "../../../shared/generated/SourceView";
import { replaceSourceToken } from "../../../marketplace/api/sources";

/** Replace the token a private Source is read with; the Source is read again with it. */
export default function ReplaceTokenModal({
  repo,
  onClose,
  onReplaced,
}: {
  repo: string;
  onClose: () => void;
  onReplaced: (source: SourceView) => void;
}) {
  const [token, setToken] = useState("");
  const [error, setError] = useState<string | null>(null);
  const saving = usePending();
  const ready = token.trim().length > 0;

  const submit = () => {
    if (!ready) return;
    setError(null);
    void saving
      .run(() => replaceSourceToken(repo, token.trim()))
      .then(
        (source) => {
          if (!source) return;
          onReplaced(source);
          onClose();
        },
        (cause: unknown) => setError(cause instanceof Error ? cause.message : "The token was not replaced."),
      );
  };

  return (
    <Modal
      title="Replace the token"
      size="m"
      onClose={onClose}
      onSubmit={submit}
      locked={saving.pending ? "Saving…" : undefined}
      data-testid="replace-token-modal"
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button tone="primary" disabled={!ready} pending={saving.pending ? "Saving…" : false} onClick={submit}>
            Replace
          </Button>
        </>
      }
    >
      <Field label="Source">
        <TextInput readOnly mono value={repo} />
      </Field>
      <Field label="Token" help="It is stored on the daemon's machine and never shown again.">
        <TextInput
          data-autofocus
          mono
          type="password"
          autoComplete="off"
          value={token}
          placeholder="Paste the new token"
          onChange={(event) => setToken(event.target.value)}
        />
      </Field>
      {error && <Banner tone="failed" title="Not replaced" detail={error} />}
    </Modal>
  );
}
