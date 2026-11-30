import { useCallback, useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import logo from "../../../../app/assets/bundled/png/galaxy.png";
import { StarField, type Scene } from "./StarField";
import "./intro.css";

declare global {
  interface Window {
    __TAURI__?: { core: {
      invoke(command: "intro_ready" | "finish_intro"): Promise<void>;
      invoke(command: "set_intro_music", args: { enabled: boolean }): Promise<void>;
    } };
  }
}

const motionPreference = window.matchMedia("(prefers-reduced-motion: reduce)");

function GalaxyIntro() {
  const [scene, setScene] = useState<Scene>("starting");
  const [ready, setReady] = useState(false);
  const [canContinue, setCanContinue] = useState(false);
  const [music, setMusic] = useState<boolean | null>(null);
  const [error, setError] = useState("");
  const pendingMusic = useRef<Promise<void>>(Promise.resolve());
  const finishing = useRef(false);
  const next = useRef<HTMLButtonElement>(null);

  const changeMusic = useCallback((enabled: boolean) => {
    const host = window.__TAURI__;
    if (!host || finishing.current) return;
    setMusic(enabled);
    // Keep fast toggles in order. Next waits until the last choice reaches Galaxy.
    pendingMusic.current = pendingMusic.current
      .then(() => host.core.invoke("set_intro_music", { enabled }))
      .catch(() => { setMusic(null); });
  }, []);

  const arrive = useCallback(() => setScene("landed"), []);

  async function continueToSetup() {
    if (!canContinue || finishing.current) return;
    finishing.current = true;
    setError("");
    try {
      if (!window.__TAURI__) throw new Error("Missing host");
      await pendingMusic.current;
      await window.__TAURI__.core.invoke("finish_intro");
    } catch {
      finishing.current = false;
      setError("Galaxy couldn’t open setup. Choose Next to try again.");
    }
  }

  useEffect(() => {
    let mounted = true;
    // Tell the host that React is ready before waiting on a visible frame.
    const request = window.__TAURI__?.core.invoke("intro_ready") ?? Promise.resolve();
    request.then(
      () => { if (mounted) setReady(true); },
      () => { if (mounted) { arrive(); setCanContinue(true); } },
    );
    return () => { mounted = false; };
  }, [arrive]);

  useEffect(() => {
    if (!ready) return;
    let frame = 0;
    let started = false;
    function beginWhenVisible() {
      cancelAnimationFrame(frame);
      if (started || document.hidden) return;
      frame = requestAnimationFrame(() => {
        started = true;
        const reduceMotion = motionPreference.matches;
        changeMusic(!reduceMotion);
        // A user may already have skipped while the host was becoming ready.
        setScene(current => current === "starting" && !reduceMotion ? "flying" : "landed");
        setCanContinue(true);
      });
    }
    beginWhenVisible();
    document.addEventListener("visibilitychange", beginWhenVisible);
    return () => {
      cancelAnimationFrame(frame);
      document.removeEventListener("visibilitychange", beginWhenVisible);
    };
  }, [ready, changeMusic]);

  useEffect(() => {
    if (scene === "landed") {
      if (canContinue) next.current?.focus({ preventScroll: true });
      return;
    }
    const changeMotion = () => { if (motionPreference.matches) arrive(); };
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        arrive();
      }
    };
    motionPreference.addEventListener("change", changeMotion);
    window.addEventListener("keydown", onKey);
    return () => {
      motionPreference.removeEventListener("change", changeMotion);
      window.removeEventListener("keydown", onKey);
    };
  }, [scene, canContinue, arrive]);

  return (
    <main aria-label="Welcome to Galaxy" className={scene}>
      <StarField scene={scene} onArrival={arrive} />
      {scene === "landed" && (
        <section className="landing" aria-labelledby="title">
          <div className="identity">
            <img className="brand" src={logo} alt="" draggable={false} />
            <h1 id="title">Galaxy</h1>
          </div>
          <button type="button" className="next" ref={next} disabled={!canContinue} onClick={continueToSetup}>
            Next <span aria-hidden="true">→</span>
          </button>
          {error && <p role="alert">{error}</p>}
        </section>
      )}
      <div className="controls">
        {music !== null && (
          <button type="button" aria-label="Tutorial music" aria-pressed={music}
            onClick={() => changeMusic(!music)}>
            <svg width="16" height="16" viewBox="0 0 24 24" aria-hidden="true">
              <path d="M4 9h4l5-4v14l-5-4H4z" />
              {music ? <path d="M16 8a6 6 0 0 1 0 8m3-11a10 10 0 0 1 0 14" /> :
                <path d="m17 9 5 6m0-6-5 6" />}
            </svg>
            Music {music ? "on" : "off"}
          </button>
        )}
        {scene !== "landed" && <button type="button" onClick={arrive}>Skip animation</button>}
      </div>
    </main>
  );
}

createRoot(document.getElementById("root")!).render(<GalaxyIntro />);
