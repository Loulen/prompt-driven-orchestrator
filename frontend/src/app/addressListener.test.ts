// The app shell's links follow the address bar on `popstate` and `hashchange`.
// The browser announces one move of the fragment with both (`location.hash =`
// and a traversal of the history fire `popstate`, then `hashchange`): the
// second is an echo of the first, which the links already followed.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { listenToAddress } from "./addressListener";

let stop: () => void = () => {};

beforeEach(() => {
  window.history.replaceState(null, "", "/");
});

afterEach(() => stop());

function hashChange(newURL?: string): HashChangeEvent {
  return new HashChangeEvent("hashchange", newURL === undefined ? {} : { newURL });
}

describe("listenToAddress", () => {
  it("follows a `popstate`, then skips the `hashchange` that announces the same move", () => {
    const follow = vi.fn();
    stop = listenToAddress(follow);
    window.history.replaceState(null, "", "#/ext/test/stats/tab/foo");
    const moved = window.location.href;
    window.dispatchEvent(new PopStateEvent("popstate"));
    // A follower rewrites the address in place meanwhile: the echo still names the link.
    window.history.replaceState(null, "", "#/runs/r-1");
    window.dispatchEvent(hashChange(moved));
    expect(follow).toHaveBeenCalledTimes(1);
    expect(follow.mock.calls[0][0]).toBeInstanceOf(PopStateEvent);
  });

  it("follows a `hashchange` toward another address, and one dispatched without its URL", () => {
    const follow = vi.fn();
    stop = listenToAddress(follow);
    window.history.replaceState(null, "", "#/runs/r-1");
    window.dispatchEvent(new PopStateEvent("popstate"));
    window.history.replaceState(null, "", "#/runs/r-2");
    window.dispatchEvent(hashChange(window.location.href));
    window.dispatchEvent(hashChange());
    expect(follow).toHaveBeenCalledTimes(3);
  });

  it("skips one echo only: the same `hashchange` again is a new move", () => {
    const follow = vi.fn();
    stop = listenToAddress(follow);
    window.history.replaceState(null, "", "#/runs/r-1");
    const moved = window.location.href;
    window.dispatchEvent(new PopStateEvent("popstate"));
    window.dispatchEvent(hashChange(moved));
    window.dispatchEvent(hashChange(moved));
    expect(follow).toHaveBeenCalledTimes(2);
  });

  it("stops following once its listener is removed", () => {
    const follow = vi.fn();
    listenToAddress(follow)();
    window.dispatchEvent(new PopStateEvent("popstate"));
    window.dispatchEvent(hashChange());
    expect(follow).not.toHaveBeenCalled();
  });
});
