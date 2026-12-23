import { Button, Modal } from "./kit";

const reload = () => window.location.reload();

/** In place of a view whose code did not load: the daemon was updated under
 *  the page (its files changed names), or the network fell. The page goes on:
 *  the person reloads it when they are done with what they typed. A view that
 *  is a window gives `onClose`, and its failure is a window too. */
export default function ViewLoadFailed({ onClose }: { onClose?: () => void }) {
  if (onClose) {
    return (
      <Modal
        title="This window could not be loaded"
        size="s"
        gestures={false}
        onClose={onClose}
        data-testid="view-load-failed"
        actions={
          <>
            <Button onClick={onClose}>Close</Button>
            <Button tone="primary" onClick={reload}>
              Reload the page
            </Button>
          </>
        }
      >
        The app was probably updated after this page was opened. Reload the page to get the new version. Save or copy
        what you typed first.
      </Modal>
    );
  }
  return (
    <div
      role="alert"
      className="flex h-full flex-col items-center justify-center gap-2 p-3 text-center text-sm text-text-2"
      data-testid="view-load-failed"
    >
      This view could not be loaded. Save or copy what you typed, then reload the page.
      <Button size="sm" onClick={reload}>
        Reload the page
      </Button>
    </div>
  );
}
