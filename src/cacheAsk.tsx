import { useEffect, useRef, useState } from "react";
import { Button } from "./ui";
import { LOCALE, t } from "./i18n";

// Asked before playing with a LarpCity that has no shader cache yet. Its first start builds one,
// 30 to 60 minutes with the input held, so the player chooses: play with another LarpCity that has
// its cache already, build this one's now, or not play. api.play asks through askNoCache; the
// <CacheAsk /> in App shows the question.

export interface CacheStatus {
  name: string;
  has_cache: boolean;
  other: { id: string; name: string; files: number } | null;
}
export type CacheAnswer = "other" | "build" | "cancel";

let show: ((s: CacheStatus, done: (a: CacheAnswer) => void) => void) | null = null;

export function askNoCache(s: CacheStatus): Promise<CacheAnswer> {
  return new Promise((resolve) => (show ? show(s, resolve) : resolve(window.confirm(t("{name} aún no tiene caché de shaders: la primera partida tarda 30 a 60 minutos. ¿Seguir?", { name: s.name })) ? "build" : "cancel")));
}

const thousands = (n: number) => n.toLocaleString(LOCALE);

export function CacheAsk() {
  const [ask, setAsk] = useState<{ s: CacheStatus; done: (a: CacheAnswer) => void } | null>(null);
  const ref = useRef<HTMLDialogElement>(null);

  useEffect(() => {
    show = (s, done) => setAsk({ s, done });
    return () => { show = null; };
  }, []);
  useEffect(() => {
    if (ask && ref.current && !ref.current.open) ref.current.showModal();
  }, [ask]);

  const answer = (a: CacheAnswer) => {
    ref.current?.close();
    ask?.done(a);
    setAsk(null);
  };

  if (!ask) return null;
  const { s } = ask;
  return (
    <dialog ref={ref} className="ask" aria-labelledby="ask-h" onCancel={(e) => { e.preventDefault(); answer("cancel"); }}
      onClose={() => { if (ask) answer("cancel"); }}>
      <h2 id="ask-h">{t("{name} aún no tiene caché de shaders", { name: s.name })}</h2>
      <p>{t("La primera partida con él la prepara: tarda ")}<strong>{t("30 a 60 minutos")}</strong>{t(", con una barra arriba, y el juego no responde hasta que llega al 100 %. Después ya arranca rápido.")}</p>
      {s.other ? (
        <p>{t("Tu ")}<strong>{s.other.name}</strong>{t(" ya la tiene hecha ({n} archivos) y tiene sus partidas.", { n: thousands(s.other.files) })}</p>
      ) : null}
      <div className="row">
        {s.other ? <Button kind="primary" onClick={() => answer("other")}>{t("jugar con {name}", { name: s.other.name })}</Button> : null}
        <Button kind={s.other ? "secondary" : "primary"} onClick={() => answer("build")}>{t("preparar la caché aquí")}</Button>
        <Button kind="quiet" onClick={() => answer("cancel")}>{t("no jugar ahora")}</Button>
      </div>
    </dialog>
  );
}
