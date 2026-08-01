// Thin wrapper around the local VeloxMeter HTTP API.
const API_BASE = typeof __API_BASE__ !== "undefined" ? __API_BASE__ : "";

async function readJson(res) {
  const data = await res.json().catch(() => null);
  if (!res.ok) {
    throw new Error(data?.error?.message || `HTTP ${res.status}`);
  }
  return data;
}

export async function fetchAllUsage() {
  const res = await fetch(`${API_BASE}/api/usage`);
  return readJson(res);
}

export async function fetchAccounts() {
  const res = await fetch(`${API_BASE}/api/accounts`);
  return readJson(res);
}

export async function saveAccount(account) {
  const res = await fetch(`${API_BASE}/api/accounts`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(account),
  });
  return readJson(res);
}

export async function removeAccount(id) {
  const res = await fetch(`${API_BASE}/api/accounts/${encodeURIComponent(id)}`, {
    method: "DELETE",
  });
  return readJson(res);
}

export async function refreshNow(provider = null) {
  const res = await fetch(`${API_BASE}/api/refresh`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ provider }),
  });
  return readJson(res);
}

export async function getConfig() {
  const res = await fetch(`${API_BASE}/api/config`);
  return readJson(res);
}

export async function saveConfig(payload) {
  const res = await fetch(`${API_BASE}/api/config`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(payload),
  });
  return readJson(res);
}
