import { useEffect, useState } from "react";
import { api, ShopState } from "./api";

// The store's catalogue comes from GitHub on every api.shop(): inicio, the rail's dot and the
// search share one copy for a few minutes instead of asking each time. The store itself always
// reads it fresh and leaves its answer here.

const FRESH = 10 * 60 * 1000;
let cache: { port: string; at: number; data: Promise<ShopState> } | null = null;
const listeners = new Set<(s: ShopState) => void>();

export function rememberShop(s: ShopState, port = cache?.port ?? ""): ShopState {
  cache = { port, at: Date.now(), data: Promise.resolve(s) };
  listeners.forEach((f) => f(s));
  return s;
}

export function getShop(port: string): Promise<ShopState> {
  if (!cache || cache.port !== port || Date.now() - cache.at > FRESH) {
    const data = api.shop();
    cache = { port, at: Date.now(), data };
    data.then((s) => listeners.forEach((f) => f(s))).catch(() => { cache = null; });
  }
  return cache.data;
}

/** The store as last read, for `port` (the active one); null until it answers or if it cannot. */
export function useShop(port: string): ShopState | null {
  const [s, setS] = useState<ShopState | null>(null);
  useEffect(() => {
    let live = true;
    getShop(port).then((x) => { if (live) setS(x); }).catch(() => { if (live) setS(null); });
    const on = (x: ShopState) => { if (live) setS(x); };
    listeners.add(on);
    return () => { live = false; listeners.delete(on); };
  }, [port]);
  return s;
}
