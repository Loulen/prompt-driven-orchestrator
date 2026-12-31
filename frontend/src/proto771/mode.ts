/** PROTOTYPE CORE-771 (throwaway): today or the proposal, and the look of the count. */
import { create } from "zustand";

export type Variant = "today" | "proposal";
export const useMode = create<{ variant: Variant; count: boolean }>(() => ({ variant: "proposal", count: true }));
export const useProposal = () => useMode((s) => s.variant === "proposal");
export const useCountShown = () => useMode((s) => s.count);
export const isProposal = () => useMode.getState().variant === "proposal";
