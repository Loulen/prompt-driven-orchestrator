// The keys are typed from the English resources: a `t()` call on a key that
// does not exist does not compile (`tsc -b`).
import "i18next";
import type { DEFAULT_NAMESPACE, resources } from "./resources";

declare module "i18next" {
  interface CustomTypeOptions {
    defaultNS: typeof DEFAULT_NAMESPACE;
    resources: (typeof resources)["en"];
  }
}
