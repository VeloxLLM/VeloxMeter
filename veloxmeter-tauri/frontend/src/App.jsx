import React, { useEffect, useState, useCallback } from "react";
import { fetchAllUsage } from "./api.js";
import ProviderCard from "./ProviderCard.jsx";

const REFRESH_MS = 30_000;

export default function App() {
  const [providers, setProviders] = useState([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState(null);
  const [lastUpdated, setLastUpdated] = useState(null);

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

  return (
    <div className="app">
      <header className="app-header">
        <div className="brand">
          <span className="logo">⏱️</span>
          <h1>VeloxMeter</h1>
        </div>
        <div className="status">
          {lastUpdated && (
            <span className="updated">
              更新于 {lastUpdated.toLocaleTimeString()}
            </span>
          )}
          <button className="refresh-btn" onClick={refresh} disabled={loading}>
            {loading ? "刷新中…" : "刷新"}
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
    </div>
  );
}
