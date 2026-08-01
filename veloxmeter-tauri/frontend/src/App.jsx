import React, { useEffect, useState, useCallback } from "react";
import { fetchAllUsage, refreshNow } from "./api.js";
import ProviderCard from "./ProviderCard.jsx";
import SettingsModal from "./SettingsModal.jsx";

const REFRESH_MS = 30_000;

export default function App() {
  const [providers, setProviders] = useState([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState(null);
  const [lastUpdated, setLastUpdated] = useState(null);
  const [settingsOpen, setSettingsOpen] = useState(false);

  const refresh = useCallback(async () => {
    try {
      const data = await fetchAllUsage();
      setProviders(data);
      setError(null);
      setLastUpdated(new Date());
    } catch (e) {
      setError(e.message);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    refresh();
    const id = setInterval(refresh, REFRESH_MS);
    return () => clearInterval(id);
  }, [refresh]);

  const handleRefreshNow = async () => {
    setLoading(true);
    try {
      await refreshNow();
      await refresh();
    } catch (e) {
      setError(e.message);
    } finally {
      setLoading(false);
    }
  };

  return (
    <div className="app">
      <header className="app-header">
        <div className="brand">
          <span className="logo">⏱️</span>
          <h1>VeloxMeter</h1>
        </div>
        <div className="status">
          {lastUpdated && (
            <span className="updated">更新于 {lastUpdated.toLocaleTimeString()}</span>
          )}
          <button className="refresh-btn" onClick={handleRefreshNow} disabled={loading}>
            {loading ? "刷新中…" : "立即刷新"}
          </button>
          <button className="ghost-btn" onClick={() => setSettingsOpen(true)}>
            设置
          </button>
        </div>
      </header>

      {error && <div className="banner error">加载失败：{error}</div>}

      <main className="grid">
        {providers.length === 0 && !loading && (
          <div className="empty">
            暂无数据。请确认已配置对应 Provider 的环境变量或凭证。
          </div>
        )}
        {providers.map((p) => (
          <ProviderCard key={p.name} provider={p} />
        ))}
      </main>

      <footer className="app-footer">
        VeloxMeter · VeloxLLM 生态 · 数据完全本地获取
      </footer>

      {settingsOpen && (
        <SettingsModal onClose={() => setSettingsOpen(false)} onSaved={refresh} />
      )}
    </div>
  );
}
