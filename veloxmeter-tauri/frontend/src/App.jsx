import React, { useEffect, useState, useCallback } from "react";
import { fetchAccounts, fetchAllUsage, getConfig, refreshNow, saveConfig } from "./api.js";
import ProviderCard from "./ProviderCard.jsx";
import AddProvider from "./AddProvider.jsx";

export default function App() {
  const [view, setView] = useState("loading"); // loading | add | dashboard
  const [providers, setProviders] = useState([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState(null);
  const [lastUpdated, setLastUpdated] = useState(null);
  const [accounts, setAccounts] = useState([]);
  const [globalWarning, setGlobalWarning] = useState(20);
  const [version, setVersion] = useState("1.0.0");
  const [savingWarning, setSavingWarning] = useState(false);
  const [editingAccount, setEditingAccount] = useState(null);

  const refresh = useCallback(async () => {
    try {
      const data = await fetchAllUsage();
      setProviders(data);
      setError(null);
      const latest = data
        .map((item) => item.updated_at)
        .filter(Boolean)
        .sort((a, b) => b - a)[0];
      setLastUpdated(latest ? new Date(latest * 1000) : null);
    } catch (e) {
      setError(e.message);
    } finally {
      setLoading(false);
    }
  }, []);

  // Only providers explicitly added by the user are monitored.
  useEffect(() => {
    Promise.all([fetchAccounts(), getConfig()])
      .then(([items, config]) => {
        setAccounts(items);
        setGlobalWarning(config.global_warning_percent ?? 20);
        setVersion(config.version || "1.0.0");
        const hasAny = items.length > 0;
        setView(hasAny ? "dashboard" : "add");
      })
      .catch(() => setView("add"))
      .finally(() => setLoading(false));
  }, []);

  useEffect(() => {
    if (view !== "dashboard") return;
    refresh();
    const timer = setInterval(refresh, 5_000);
    return () => clearInterval(timer);
  }, [view, refresh]);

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

  const handleSaveGlobalWarning = async () => {
    const percent = Number(globalWarning);
    if (!Number.isFinite(percent) || percent < 0 || percent > 100) {
      setError("全局预警百分比必须在 0 到 100 之间。");
      return;
    }
    setSavingWarning(true);
    try {
      await saveConfig({ global_warning_percent: percent });
      await refreshNow();
      await refresh();
    } catch (e) {
      setError(e.message);
    } finally {
      setSavingWarning(false);
    }
  };

  const handleAccountsChanged = useCallback(async (refreshAfter = true) => {
    const nextAccounts = await fetchAccounts();
    setAccounts(nextAccounts);
    const hasConfigured = nextAccounts.length > 0;
    setView(hasConfigured ? "dashboard" : "add");
    if (!refreshAfter) return;
    setLoading(true);
    try {
      await refreshNow();
      if (hasConfigured) await refresh();
    } finally {
      setLoading(false);
    }
  }, [refresh]);

  if (view === "add") {
    return (
      <div className="app">
        <AddProvider
          accounts={accounts}
          onChanged={handleAccountsChanged}
          onOpenDashboard={() => setView("dashboard")}
          editAccount={editingAccount}
          onEditClosed={() => {
            setEditingAccount(null);
            if (accounts.length > 0) setView("dashboard");
          }}
        />
        <footer className="app-footer">VeloxMeter v{version} · 数据在本机获取与保存</footer>
      </div>
    );
  }

  return (
    <div className="app">
      <header className="app-header">
        <div className="brand">
          <h1>VeloxMeter</h1>
        </div>
        <div className="status">
          {lastUpdated && (
            <span className="updated">更新于 {lastUpdated.toLocaleTimeString()}</span>
          )}
          <span className="updated">自动刷新 60–120 秒</span>
          <div className="global-warning-control">
            <span>全局预警：剩余</span>
            <input
              type="number"
              min="0"
              max="100"
              value={globalWarning}
              onChange={(event) => setGlobalWarning(event.target.value)}
              aria-label="全局预警百分比"
            />
            <span>%</span>
            <button onClick={handleSaveGlobalWarning} disabled={savingWarning}>
              {savingWarning ? "保存中" : "保存"}
            </button>
          </div>
          <button className="ghost-btn" onClick={() => setView("add")}>
            添加供应商账号
          </button>
          <button className="refresh-btn" onClick={handleRefreshNow} disabled={loading}>
            {loading ? "刷新中…" : "立即刷新"}
          </button>
        </div>
      </header>

      {error && <div className="banner error">加载失败：{error}</div>}

      <main className="grid">
        {providers.length === 0 && !loading && (
          <div className="empty">
            暂无数据，请添加供应商账号或检查 Cookie。
          </div>
        )}
        {providers.map((p) => (
          <ProviderCard
            key={p.account_id}
            provider={p}
            onEdit={() => {
              const account = accounts.find((item) => item.id === p.account_id);
              if (!account) {
                setError("没有找到这个账号，请刷新后重试。");
                return;
              }
              setEditingAccount(account);
              setView("add");
            }}
          />
        ))}
      </main>

      <footer className="app-footer">
        VeloxMeter v{version} · 数据在本机获取与保存
      </footer>

    </div>
  );
}
