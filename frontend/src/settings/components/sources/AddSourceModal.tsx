import { useState } from "react";
import { FolderGit2, Globe } from "lucide-react";
import { Banner, Button, Field, Modal, Segmented, TextInput, usePending } from "../../../shared/ui/kit";
import type { SourceView } from "../../../shared/generated/SourceView";
import { addSource } from "../../../marketplace/api/sources";
import { brandName } from "../../../shared/ui/brand/brand";
import { canonicalSource, sourceForm, sourceRefusal } from "../../../marketplace/model/source";

type Access = "public" | "private";

/**
 * « Add a Source »: a GitHub repository (`owner/name`, or its URL) or the https
 * address of an index hosted anywhere; public, or private and read with a
 * token. The form is recognised while typing; a form the daemon would refuse is
 * refused here, on blur or on Add. The token is sent once and never shown again.
 */
export default function AddSourceModal({
  onClose,
  onAdded,
}: {
  onClose: () => void;
  onAdded: (source: SourceView) => void;
}) {
  const [repo, setRepo] = useState("");
  const [blurred, setBlurred] = useState(false);
  const [access, setAccess] = useState<Access>("public");
  const [token, setToken] = useState("");
  const [error, setError] = useState<string | null>(null);
  const adding = usePending();
  const form = sourceForm(repo);
  const refusal = sourceRefusal(repo);
  const recognised = form === "repository" || form === "address";
  const ready = recognised && (access === "public" || token.trim().length > 0);

  const submit = () => {
    if (!ready) {
      setBlurred(true);
      return;
    }
    setError(null);
    void adding
      .run(() => addSource(canonicalSource(repo), access === "private" ? token.trim() : undefined))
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
      <Field
        label="Source"
        help="A GitHub repository that publishes an index, or the https address of an index hosted anywhere."
        error={blurred ? refusal : null}
      >
        <TextInput
          data-autofocus
          mono
          value={repo}
          placeholder="owner/name or https://…/index.json"
          onChange={(event) => setRepo(event.target.value)}
          onBlur={() => setBlurred(true)}
        />
      </Field>
      {recognised && (
        <p className="mk-note" data-testid="add-source-form">
          {form === "repository" ? (
            <>
              <FolderGit2 size={14} aria-hidden /> GitHub repository <code>{canonicalSource(repo)}</code>: {brandName()} reads its index on the default branch.
            </>
          ) : (
            <>
              <Globe size={14} aria-hidden /> Index address: {brandName()} reads it as is, and downloads from the addresses it gives.
            </>
          )}
        </p>
      )}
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
        <Field label="Token" help={
            form === "address"
              ? "Sent only to the host of the index. Stored on the daemon's machine and never shown again."
              : "A read-only token. It is stored on the daemon's machine and never shown again."
          }>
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
