import { useCallback, useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import logo from "../../../../app/assets/bundled/png/galaxy.png";
import { StarField, type Scene } from "./StarField";
import { playScore } from "./soundtrack";
import "./intro.css";

declare global {
  interface Window {
    __TAURI__?: { core: { invoke: (command: "intro_ready" | "finish_intro") => Promise<void> } };
  }
}

const motionPreference = window.matchMedia("(prefers-reduced-motion: reduce)");

function GalaxyIntro() {
  const [scene, setScene] = useState<Scene>("starting");
  const [ready, setReady] = useState(false);
  const [audible, setAudible] = useState(false);
  const [audioAvailable, setAudioAvailable] = useState(typeof AudioContext !== "undefined");
  const [error, setError] = useState("");
  const start = useRef(0);
  const currentAudio = useRef<AudioContext | null>(null);
  const finishing = useRef(false);
  const next = useRef<HTMLButtonElement>(null);

  const stopSound = useCallback(() => {
    const context = currentAudio.current;
    if (!context) return;
    currentAudio.current = null;
    context.onstatechange = null;
    if (context.state !== "closed") void context.close().catch(() => {});
    setAudible(false);
  }, []);

  const startSound = useCallback(() => {
    if (finishing.current || typeof AudioContext === "undefined") return;
    let context = currentAudio.current;
    if (!context) {
      try {
        context = new AudioContext();
      } catch {
        setAudioAvailable(false);
        return;
      }
      currentAudio.current = context;
      const session = context;
      let scheduled = false;
      function updateSound() {
        if (currentAudio.current !== session || finishing.current) return;
        const running = session.state === "running";
        setAudible(running);
        if (running && !scheduled) {
          scheduled = true;
          playScore(session, (performance.now() - start.current) / 1000);
        }
      }
      context.onstatechange = updateSound;
      updateSound();
    }
    // Some webviews require a click before an AudioContext can play.
    if (context.state !== "running") void context.resume().catch(() => {});
  }, []);

  const arrive = useCallback(() => {
    stopSound();
    setScene("landed");
  }, [stopSound]);

  async function continueToSetup() {
    if (finishing.current) return;
    finishing.current = true;
    setError("");
    try {
      if (!window.__TAURI__) throw new Error("Missing host");
      await window.__TAURI__.core.invoke("finish_intro");
    } catch {
      finishing.current = false;
      setError("Galaxy couldn’t open setup. Choose Next to try again.");
    }
  }

  useEffect(() => {
    let mounted = true;
    // The native window may start hidden. Tell the host that React is ready
    // before waiting on a visible animation frame.
    const request = window.__TAURI__?.core.invoke("intro_ready") ?? Promise.resolve();
    request.then(
      () => { if (mounted) setReady(true); },
      () => { if (mounted) arrive(); },
    );
    return () => { mounted = false; };
  }, [arrive]);

  useEffect(() => {
    if (scene !== "starting" || !ready) return;
    let frame = 0;
    function beginWhenVisible() {
      cancelAnimationFrame(frame);
      if (document.hidden) return;
      frame = requestAnimationFrame(() => {
        if (motionPreference.matches) {
          arrive();
        } else {
          start.current = performance.now();
          setScene("flying");
          startSound();
        }
      });
    }
    beginWhenVisible();
    document.addEventListener("visibilitychange", beginWhenVisible);
    return () => {
      cancelAnimationFrame(frame);
      document.removeEventListener("visibilitychange", beginWhenVisible);
    };
  }, [ready, scene, arrive, startSound]);

  useEffect(() => {
    if (scene === "landed") {
      next.current?.focus({ preventScroll: true });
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
  }, [scene, arrive]);

  useEffect(() => {
    window.addEventListener("pagehide", stopSound);
    return () => {
      window.removeEventListener("pagehide", stopSound);
      stopSound();
    };
  }, [stopSound]);

  return (
    <main aria-label="Welcome to Galaxy" className={scene}>
      <StarField scene={scene} onArrival={arrive} />
      {scene === "landed" ? (
        <section className="landing" aria-labelledby="title">
          <div className="identity">
            <img className="brand" src={logo} alt="" draggable={false} />
            <h1 id="title">Galaxy</h1>
          </div>
          <button type="button" className="next" ref={next} onClick={continueToSetup}>
            Next <span aria-hidden="true">→</span>
          </button>
          {error && <p role="alert">{error}</p>}
        </section>
      ) : (
        <div className="controls">
          {audioAvailable && scene === "flying" && (
            <button type="button" aria-label="Intro sound" aria-pressed={audible}
              onClick={audible ? stopSound : startSound}>
              <svg width="16" height="16" viewBox="0 0 24 24" aria-hidden="true">
                <path d="M4 9h4l5-4v14l-5-4H4z" />
                {audible ? <path d="M16 8a6 6 0 0 1 0 8m3-11a10 10 0 0 1 0 14" /> :
                  <path d="m17 9 5 6m0-6-5 6" />}
              </svg>
              Sound {audible ? "on" : "off"}
            </button>
          )}
          <button type="button" onClick={arrive}>Skip animation</button>
        </div>
      )}
    </main>
  );
}

createRoot(document.getElementById("root")!).render(<GalaxyIntro />);
