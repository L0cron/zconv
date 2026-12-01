// Reuse thumbnails across queue/route changes and limit expensive native decoders.
export function createPreviewCache<T>(capacity = 32, concurrency = 2, ttlMs = 60_000) {
  const cache = new Map<string, { promise: Promise<T>; time: number }>();
  const waiting: (() => void)[] = [];
  let active = 0;
  function pump() {
    while (active < concurrency && waiting.length) waiting.shift()!();
  }
  return {
    get(key: string, load: () => Promise<T>): Promise<T> {
      const existing = cache.get(key);
      if (existing && Date.now() - existing.time < ttlMs) return existing.promise;
      let run!: () => void;
      const promise = new Promise<T>((resolve, reject) => {
        run = () => {
          active++;
          Promise.resolve().then(load).then(resolve, reject).finally(() => { active--; pump(); });
        };
      });
      cache.delete(key);
      cache.set(key, { promise, time: Date.now() });
      while (cache.size > capacity) cache.delete(cache.keys().next().value!);
      void promise.catch(() => { if (cache.get(key)?.promise === promise) cache.delete(key); });
      waiting.push(run); pump();
      return promise;
    },
  };
}
