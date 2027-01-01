import { useTranslation } from "react-i18next";
import { tildify } from "../../../lib/homePath";
import LockedField from "./LockedField";

interface Props {
  path: string;
  home: string | null;
  /** Why the caller may not write the guard, and so not move it. */
  refusal: string;
  /** What is wrong with the repository, if anything. */
  error?: string | null;
}

/**
 * The repository of a Trigger whose guard the caller may not write (ACD-717):
 * the guard runs there, so it is locked as the guard is.
 */
export default function LockedRepo({ path, home, refusal, error }: Props) {
  const { t } = useTranslation("trigger");
  return (
    <div className="tg-locked">
      <LockedField
        id="target-repo"
        value={tildify(path, home)}
        title={path}
        label={t("guard.repo")}
        testId="target-repo-locked"
      />
      <p className="tg-locked__why" data-testid="repo-locked-reason">
        {refusal} {t("guard.runsInRepo")}
      </p>
      {error && (
        <span className="ln-err" role="alert" data-testid="repo-locked-error">
          {error}
        </span>
      )}
    </div>
  );
}
