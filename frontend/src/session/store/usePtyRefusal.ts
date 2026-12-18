import { useCallback, useRef, useState } from "react";
import { fetchPtyAccess } from "../api/sessions";
import { refusalOfAccess } from "../model/ptyRefusal";

/** Why the terminal of a session stays empty, once its PTY upgrade was refused. */
export interface PtyRefusal {
  /** The sentence a person reads, `null` while the terminal is not refused. */
  refusal: string | null;
  /** The upgrade ended before it opened: ask the daemon why, in HTTP. */
  askWhy: () => void;
  /** A socket opened: whatever was refused before is no longer. */
  admitted: () => void;
}

/**
 * The refusal of a session's terminal. A browser reads neither the status nor
 * the body of a refused WebSocket upgrade: when the PTY ends before it opened,
 * the access route says whether it was refused, and with which sentence.
 * Only the last question counts: an answer that comes back after another
 * question, an opened socket or a switch of session is dropped.
 */
export function usePtyRefusal(session: string): PtyRefusal {
  const [refused, setRefused] = useState<{ session: string; sentence: string } | null>(null);
  const asked = useRef(0);
  const askWhy = useCallback(() => {
    const question = ++asked.current;
    fetchPtyAccess(session).then(
      () => {
        if (asked.current === question) setRefused(null);
      },
      (error: unknown) => {
        const sentence = refusalOfAccess(error);
        if (asked.current === question && sentence !== null) setRefused({ session, sentence });
      },
    );
  }, [session]);
  const admitted = useCallback(() => {
    asked.current++;
    setRefused(null);
  }, []);
  return { refusal: refused?.session === session ? refused.sentence : null, askWhy, admitted };
}
