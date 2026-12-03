const button = document.getElementById("offline-toggle");
const status = document.getElementById("offline-status");
const scope = new URL("./", location.href).href;
const workerUrl = new URL("offline-worker.js", scope).href;
const prefix = "stealth-offline:" + encodeURIComponent(scope) + ":";
const serviceWorker = navigator.serviceWorker;

function show(enabled, message) {
  button.textContent = enabled ? "Disable offline mode" : "Enable offline mode";
  status.textContent = message;
}

async function ownRegistration() {
  const registration = await serviceWorker.getRegistration(scope);
  if (!registration || registration.scope !== scope) return null;
  const workers = [registration.installing, registration.waiting, registration.active].filter(Boolean);
  return workers.length && workers.every(worker => worker.scriptURL === workerUrl) ? registration : null;
}

function waitForInstall(registration) {
  if (registration.active || registration.waiting) return Promise.resolve();
  const worker = registration.installing;
  if (!worker) return Promise.reject(new Error("No offline worker was installed."));
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => { cleanup(); reject(new Error("Offline setup timed out.")); }, 20000);
    function cleanup() {
      clearTimeout(timer);
      worker.removeEventListener("statechange", check);
    }
    function check() {
      if (["activated", "redundant"].includes(worker.state)) {
        cleanup();
        if (worker.state === "activated") resolve();
        else reject(new Error("The browser could not store a complete offline build."));
      }
    }
    worker.addEventListener("statechange", check);
    check();
  });
}

if (serviceWorker && "caches" in globalThis) {
  button.hidden = false;
  void ownRegistration().then(registration => {
    if (registration?.active) show(true, "Offline mode is enabled.");
  }).catch(() => {});
  button.addEventListener("click", async () => {
    button.disabled = true;
    try {
      const registration = await ownRegistration();
      if (registration) {
        if (!await registration.unregister()) throw new Error("Could not disable offline mode.");
        const names = await caches.keys();
        await Promise.all(names.filter(name => name.startsWith(prefix)).map(name => caches.delete(name)));
        show(false, "Offline mode is disabled. Reload to switch back to network loading.");
      } else {
        // Never replace a different worker registered for this same scope.
        const existing = await serviceWorker.getRegistration(scope);
        if (existing?.scope === scope) throw new Error("Another app already controls offline storage here.");
        status.textContent = "Saving the app for offline use…";
        const newRegistration = await serviceWorker.register(workerUrl, {scope, updateViaCache: "none"});
        try { await waitForInstall(newRegistration); }
        catch (error) {
          await newRegistration.unregister();
          throw error;
        }
        show(true, "Offline mode is enabled.");
      }
    } catch (error) {
      status.textContent = error.message || "Offline mode is unavailable.";
    } finally {
      button.disabled = false;
    }
  });
}
