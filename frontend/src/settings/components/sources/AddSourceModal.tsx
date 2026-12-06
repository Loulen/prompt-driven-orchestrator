import { useState } from "react";
import { Banner, Button, Field, Modal, Segmented, TextInput, usePending } from "../../../shared/ui/kit";
import type { SourceView } from "../../../shared/generated/SourceView";
import { addSource } from "../../../marketplace/api/sources";

type Access = "public" | "private";

/**
 * « Add a Source »: a GitHub repository, named `owner/name` or by its URL;
 * public, or private and read with a token. The token is sent once and never
 * shown again.
 */
export default function AddSourceModal({
  onClose,
  onAdded,
}: {
  onClose: () => void;
  onAdded: (source: SourceView) => void;
}) {
  const [repo, setRepo] = useState("");
  const [access, setAccess] = useState<Access>("public");
  const [token, setToken] = useState("");
  const [error, setError] = useState<string | null>(null);
  const adding = usePending();
  const ready = repo.trim().length > 0 && (access === "public" || token.trim().length > 0);

  const submit = () => {
    if (!ready) return;
    setError(null);
    void adding
      .run(() => addSource(repo.trim(), access === "private" ? token.trim() : undefined))
      .then(
        (source) => {
          if (!source) return;
          onAdded(source);
          onClose();
        },
        (cause: unknown) => setError(cause instanceof Error ? cause.message : "The Source was not added."),
      );
  };

  return (
    <Modal
      title="Add a Source"
      size="m"
      onClose={onClose}
      onSubmit={submit}
      locked={adding.pending ? "Adding…" : undefined}
      data-testid="add-source-modal"
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button tone="primary" disabled={!ready} pending={adding.pending ? "Adding…" : false} onClick={submit}>
            Add
          </Button>
        </>
      }
    >
      <Field label="Repository" help="A GitHub repository whose Releases publish extensions.">
        <TextInput
          data-autofocus
          value={repo}
          placeholder="owner/name or https://github.com/owner/name"
          onChange={(event) => setRepo(event.target.value)}
        />
      </Field>
      <Field label="Access">
        <Segmented
          label="Access"
          size="sm"
          value={access}
          onChange={setAccess}
          items={[
            { value: "public", label: "Public" },
            { value: "private", label: "Private, with a token" },
          ]}
        />
      </Field>
      {access === "private" && (
        <Field label="Token" help="A read-only token. It is stored on the daemon's machine and never shown again.">
          <TextInput
            mono
            type="password"
            autoComplete="off"
            value={token}
            placeholder="Paste the token"
            onChange={(event) => setToken(event.target.value)}
          />
        </Field>
      )}
      {error && <Banner tone="failed" title="Not added" detail={error} />}
    </Modal>
  );
}
