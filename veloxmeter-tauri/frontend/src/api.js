// Thin wrapper around the local VeloxMeter HTTP API.
const API_BASE = typeof __API_BASE__ !== "undefined" ? __API_BASE__ : "";

export async function fetchAllUsage() {
  const res = await fetch(`${API_BASE}/api/usage`);
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  return res.json();
}

export async function fetchProviders() {
  const res = await fetch(`${API_BASE}/api/providers`);
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  return res.json();
}

export async function fetchUsage(provider, method, mode) {
  const params = new URLSearchParams();
  if (method) params.set("method", method);
  if (mode) params.set("mode", mode);
  const qs = params.toString();
  const res = await fetch(`${API_BASE}/api/usage/${provider}${qs ? `?${qs}` : ""}`);
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  return res.json();
}

export async function refreshNow() {
  const res = await fetch(`${API_BASE}/api/refresh`, { method: "POST", body: "{}" });
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  return res.json();
}

export async function getConfig() {
  const res = await fetch(`${API_BASE}/api/config`);
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  return res.json();
}

export async function saveConfig(payload) {
  const res = await fetch(`${API_BASE}/api/config`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(payload),
  });
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  return res.json();
}

export async function getCredentials() {
  const res = await fetch(`${API_BASE}/api/credentials`);
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  return res.json();
}

export async function saveCredentials(creds) {
  const res = await fetch(`${API_BASE}/api/credentials`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ credentials: creds }),
  });
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  return res.json();
}
