import { useEffect, useState } from "react";
import Markdown from "react-markdown";
import type { ExtensionListing } from "../../shared/generated/ExtensionListing";
import type { ReadmeView } from "../../shared/generated/ReadmeView";
import { MARKDOWN_COMPONENTS, REMARK_PLUGINS } from "../../shared/markdown/plugins";
import { fetchReadme } from "../api/marketplace";
import { readmeRehypePlugins } from "../model/readme";

type Loaded = { key: string; readme: ReadmeView | null };

/**
 * The extension's README. A repository that publishes several extensions gives
 * each its own; one without says so and shows the repository's.
 */
export default function ReadmeTab({ listing }: { listing: ExtensionListing }) {
  const key = `${listing.source}:${listing.id}`;
  const [loaded, setLoaded] = useState<Loaded | null>(null);
  useEffect(() => {
    let current = true;
    fetchReadme(listing.source, listing.id).then(
      (readme) => current && setLoaded({ key, readme }),
      () => current && setLoaded({ key, readme: null }),
    );
    return () => {
      current = false;
    };
  }, [key, listing.source, listing.id]);
  if (loaded?.key !== key) return <p className="mk-note">Reading the README…</p>;
  const { readme } = loaded;
  if (!readme) return <p className="mk-note">This extension has no README.</p>;
  return (
    <div data-testid="marketplace-readme">
      {!readme.own && (
        <p className="mk-note" data-testid="marketplace-readme-caption">
          {listing.name} has no README of its own: this is the README of {listing.source}, which publishes{" "}
          {readme.published} extensions.
        </p>
      )}
      <div className="artifact-markdown mk-readme">
        <Markdown
          remarkPlugins={REMARK_PLUGINS}
          rehypePlugins={readmeRehypePlugins({ source: listing.source, tag: readme.tag, folder: readme.folder })}
          components={MARKDOWN_COMPONENTS}
        >
          {readme.markdown}
        </Markdown>
      </div>
    </div>
  );
}
