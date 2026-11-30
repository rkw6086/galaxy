import { useCallback, useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import logo from "../../../../app/assets/bundled/png/galaxy.png";
import { StarField } from "./StarField";
import { playScore } from "./soundtrack";
import "./intro.css";

declare global {
  interface Window {
    __TAURI__?: { core: { invoke: (command: "finish_intro") => Promise<void> } };
  }
}

const duration = 8000;
const motionPreference = window.matchMedia("(prefers-reduced-motion: reduce)");

function GalaxyIntro() {
  const [reducedMotion, setReducedMotion] = useState(motionPreference.matches);
  const [audible, setAudible] = useState(false);
  const [audioAvailable, setAudioAvailable] = useState(typeof AudioContext !== "undefined");
  const [error, setError] = useState("");
  const start = useRef(performance.now());
  const currentAudio = useRef<AudioContext | null>(null);
  const finishing = useRef(false);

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
    // Some webviews defer playback until the first click. Keep Skip usable and
    // let the Sound button resume the same context in a trusted input event.
    if (context.state === "suspended") void context.resume().catch(() => {});
  }, []);

  const finish = useCallback(async () => {
    if (finishing.current) return;
    finishing.current = true;
    stopSound();
    try {
      if (!window.__TAURI__) throw new Error("Missing host");
      await window.__TAURI__.core.invoke("finish_intro");
    } catch {
      finishing.current = false;
      setError("Galaxy couldn’t continue. Select Skip to try again.");
    }
  }, [stopSound]);

  useEffect(() => {
    const changeMotion = () => {
      setReducedMotion(motionPreference.matches);
      if (motionPreference.matches) stopSound();
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        void finish();
      }
    };
    if (!motionPreference.matches) startSound();
    motionPreference.addEventListener("change", changeMotion);
    window.addEventListener("keydown", onKey);
    window.addEventListener("pagehide", stopSound);
    return () => {
      motionPreference.removeEventListener("change", changeMotion);
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("pagehide", stopSound);
      stopSound();
    };
  }, [finish, startSound, stopSound]);

  useEffect(() => {
    const remaining = Math.max(0, duration - (performance.now() - start.current));
    const timeout = window.setTimeout(finish, reducedMotion ? Math.min(remaining, 1500) : remaining);
    return () => window.clearTimeout(timeout);
  }, [reducedMotion, finish]);

  return (
    <main aria-label="Welcome to Galaxy">
      <StarField reducedMotion={reducedMotion} />
      <div className="stardust" aria-hidden="true" />
      <img className="brand" src={logo} alt="Galaxy" draggable={false} />
      <div className="controls">
        {error && <p role="alert">{error}</p>}
        {audioAvailable && (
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
        <button type="button" onClick={finish}>
          Skip <span aria-hidden="true">→</span>
        </button>
      </div>
    </main>
  );
}

createRoot(document.getElementById("root")!).render(<GalaxyIntro />);
