import type { Page } from "@playwright/test";

// What surrounds the page on a person's desktop, and which a headless browser has not: other
// windows in front of it, and the system's notifications. The page's own code runs unchanged.

interface Shown {
  title: string;
  body?: string;
  onclick: ((event: Event) => void) | null;
}
interface Desk {
  behind: boolean;
  shown: Shown[];
}
type WithDesk = Window & { desk: Desk };

export class Desktop {
  constructor(private readonly page: Page) {}

  /** Before the page loads. The browser has not been asked for notifications yet, and will accept. */
  async install(): Promise<void> {
    await this.page.addInitScript(() => {
      const desk: Desk = { behind: false, shown: [] };
      Object.assign(window, { desk });
      Object.defineProperty(document, "visibilityState", { get: () => (desk.behind ? "hidden" : "visible") });
      Object.defineProperty(document, "hidden", { get: () => desk.behind });
      let permission: NotificationPermission = "default";
      window.Notification = class {
        static get permission() {
          return permission;
        }
        static async requestPermission() {
          return (permission = "granted");
        }
        onclick = null;
        body?: string;
        constructor(
          readonly title: string,
          options: NotificationOptions = {},
        ) {
          if (permission !== "granted") throw new TypeError("notifications were not allowed");
          this.body = options.body;
          desk.shown.push(this);
        }
        close() {}
      } as unknown as typeof Notification;
    });
  }

  /** Another window comes in front of the page, or leaves. */
  async behind(yes: boolean): Promise<void> {
    await this.page.evaluate((behind) => {
      (window as unknown as WithDesk).desk.behind = behind;
      document.dispatchEvent(new Event("visibilitychange"));
    }, yes);
  }

  /** Every notification since the page loaded, as its title and its text. */
  notifications(): Promise<string[]> {
    return this.page.evaluate(() => (window as unknown as WithDesk).desk.shown.map(({ title, body }) => `${title} | ${body}`));
  }

  /** A click on the last notification: the system brings the page back in front. */
  async clickNotification(): Promise<void> {
    await this.behind(false);
    await this.page.evaluate(() => (window as unknown as WithDesk).desk.shown.at(-1)!.onclick!(new Event("click")));
  }
}
