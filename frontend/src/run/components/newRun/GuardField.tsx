import { FlaskConical } from "lucide-react";
import GuardTestResult from "../../../trigger/components/GuardTestResult";
import { Button, TextInput } from "../../../shared/ui/kit";
import type { NewRunForm } from "../../store/newRun/useNewRunForm";

/** The guard of the Trigger form (#161), and its dry-run (#350): the command as typed. */
export default function GuardField({ form }: { form: NewRunForm }) {
  const {
    selectedPipeline, repoValid, input, guardCommand, setGuardCommand, guardTest, setGuardTest,
    guardTesting, guardTestError, setGuardTestError, promptOptional, onTestGuard,
  } = form;
  return (
    <div className="ln-col ln-grow">
      <div className="ln-line">
        <TextInput
          mono
          className="ln-grow"
          placeholder="gh issue list --label ready | grep ."
          aria-label="Guard command"
          spellCheck={false}
          value={guardCommand}
          onChange={(e) => {
            setGuardCommand(e.target.value);
            // A verdict is stale the moment the command changes (#350).
            setGuardTest(null);
            setGuardTestError(null);
          }}
          data-testid="guard-command-input"
        />
        <Button
          icon={FlaskConical}
          onClick={onTestGuard}
          disabled={!guardTesting && (!repoValid || guardCommand.trim().length === 0)}
          pending={guardTesting && "Testing…"}
          title={!repoValid ? "Choose a repository first" : "Test guard"}
          data-testid="guard-test-button"
        >
          Test
        </Button>
      </div>
      {guardTestError && (
        <span className="ln-err" role="alert" data-testid="guard-test-error">
          {guardTestError}
        </span>
      )}
      {guardTest && (
        <GuardTestResult
          result={guardTest}
          caveat={
            // The guard passes, but a real fire of a prompt-required
            // pipeline with no resolved input would be rejected: the
            // server's rule, read off the actual stdout.
            guardTest.outcome === "pass" &&
            guardTest.stdout.trim() === "" &&
            selectedPipeline &&
            !promptOptional &&
            input.trim() === "" ? (
              <span className="ln-err" data-testid="guard-test-caveat">
                Empty input: the fire would be rejected
              </span>
            ) : undefined
          }
        />
      )}
    </div>
  );
}
