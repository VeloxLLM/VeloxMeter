import React, { useEffect, useState } from "react";
import { removeAccount, saveAccount } from "./api.js";

const DEFAULT_WARNING = 20;

function WarningFields({ useGlobal, setUseGlobal, percent, setPercent }) {
  return (
    <div className="field-row warning-fields">
      <label className="field">
        <span>余额预警</span>
        <select
          value={useGlobal ? "global" : "custom"}
          onChange={(event) => setUseGlobal(event.target.value === "global")}
        >
          <option value="global">使用全局设置</option>
          <option value="custom">单独设置</option>
        </select>
      </label>
      {!useGlobal && (
        <label className="field">
          <span>剩余额度低于（%）</span>
          <input
            type="number"
            min="0"
            max="100"
            value={percent}
            onChange={(event) => setPercent(event.target.value)}
          />
        </label>
      )}
    </div>
  );
}

function ChatGptAuthFields({ authMethod, setAuthMethod, secret, setSecret, editing }) {
  return (
    <>
      <label className="field">
        <span>登录凭证</span>
        <select value={authMethod} onChange={(event) => setAuthMethod(event.target.value)}>
          <option value="codex_local">读取本机 Codex 登录（推荐）</option>
          <option value="cookie">ChatGPT Cookie</option>
          <option value="access_token">Access Token</option>
        </select>
      </label>

      {authMethod === "codex_local" && (
        <p className="hint credential-note">
          从 CODEX_HOME/auth.json 或 ~/.codex/auth.json 读取当前登录；程序不会把 Token 返回到页面。
        </p>
      )}

      {authMethod === "cookie" && (
        <label className="field">
          <span>ChatGPT Cookie</span>
          <textarea
            value={secret}
            onChange={(event) => setSecret(event.target.value)}
            placeholder={editing ? "留空表示保持当前 Cookie" : "粘贴 chatgpt.com 的完整 Cookie"}
            rows={5}
            autoComplete="off"
            spellCheck={false}
          />
        </label>
      )}

      {authMethod === "access_token" && (
        <label className="field">
          <span>Access Token</span>
          <textarea
            value={secret}
            onChange={(event) => setSecret(event.target.value)}
            placeholder={editing ? "留空表示保持当前 Token" : "粘贴 ChatGPT Access Token"}
            rows={4}
            autoComplete="off"
            spellCheck={false}
          />
        </label>
      )}
    </>
  );
}

function ProxyFields({ enabled, setEnabled, url, setUrl, username, setUsername, password, setPassword, editing }) {
  return (
    <div className="proxy-section">
      <label className="toggle-row">
        <input
          type="checkbox"
          checked={enabled}
          onChange={(event) => setEnabled(event.target.checked)}
        />
        <span>使用 SOCKS5 代理访问 ChatGPT</span>
      </label>
      {enabled && (
        <div className="proxy-fields">
          <label className="field proxy-url-field">
            <span>代理地址</span>
            <input
              value={url}
              onChange={(event) => setUrl(event.target.value)}
              placeholder="socks5h://127.0.0.1:2080"
              autoComplete="off"
              spellCheck={false}
            />
          </label>
          <div className="field-row proxy-auth-row">
            <label className="field">
              <span>用户名（可选）</span>
              <input value={username} onChange={(event) => setUsername(event.target.value)} />
            </label>
            <label className="field">
              <span>密码（可选）</span>
              <input
                type="password"
                value={password}
                onChange={(event) => setPassword(event.target.value)}
                placeholder={editing ? "留空保持当前密码" : ""}
                autoComplete="new-password"
              />
            </label>
          </div>
          <p className="hint">推荐使用 socks5h://，域名解析也会经过代理。</p>
        </div>
      )}
    </div>
  );
}

function validPercent(useGlobal, value) {
  const percent = Number(value);
  return useGlobal || (Number.isFinite(percent) && percent >= 0 && percent <= 100);
}

function authLabel(account) {
  if (account.provider === "opencode") return "Cookie";
  if (account.auth_method === "codex_local") return "本机 Codex 登录";
  if (account.auth_method === "access_token") return "Access Token";
  return "Cookie";
}

export default function AddProvider({
  accounts,
  onChanged,
  onOpenDashboard,
  editAccount = null,
  onEditClosed,
}) {
  const [provider, setProvider] = useState("opencode");
  const [alias, setAlias] = useState("");
  const [secret, setSecret] = useState("");
  const [authMethod, setAuthMethod] = useState("codex_local");
  const [useProxy, setUseProxy] = useState(false);
  const [proxyUrl, setProxyUrl] = useState("socks5h://127.0.0.1:2080");
  const [proxyUsername, setProxyUsername] = useState("");
  const [proxyPassword, setProxyPassword] = useState("");
  const [useGlobalWarning, setUseGlobalWarning] = useState(true);
  const [warningPercent, setWarningPercent] = useState(DEFAULT_WARNING);

  const [editing, setEditing] = useState(null);
  const [editAlias, setEditAlias] = useState("");
  const [editSecret, setEditSecret] = useState("");
  const [editAuthMethod, setEditAuthMethod] = useState("cookie");
  const [editUseProxy, setEditUseProxy] = useState(false);
  const [editProxyUrl, setEditProxyUrl] = useState("");
  const [editProxyUsername, setEditProxyUsername] = useState("");
  const [editProxyPassword, setEditProxyPassword] = useState("");
  const [editUseGlobal, setEditUseGlobal] = useState(true);
  const [editWarningPercent, setEditWarningPercent] = useState(DEFAULT_WARNING);

  const [saving, setSaving] = useState(false);
  const [error, setError] = useState(null);
  const [editError, setEditError] = useState(null);

  const selectedAuth = provider === "opencode" ? "cookie" : authMethod;

  const handleProviderChange = (nextProvider) => {
    setProvider(nextProvider);
    setSecret("");
    setUseProxy(false);
    if (nextProvider === "chatgpt" && !alias.trim()) setAlias("ChatGPT");
  };

  const validateAccount = ({ providerName, aliasValue, method, secretValue, globalWarning, warningValue, proxyEnabled, proxyAddress, editingAccount }) => {
    if (!aliasValue.trim()) return "请填写账号别名。";
    if (!validPercent(globalWarning, warningValue)) return "预警百分比必须在 0 到 100 之间。";
    const sameMethod = editingAccount?.auth_method === method;
    if (method === "cookie" && !secretValue.trim() && !(editingAccount && sameMethod && editingAccount.credential_configured)) {
      return `请粘贴 ${providerName === "opencode" ? "OpenCode" : "ChatGPT"} Cookie。`;
    }
    if (method === "access_token" && !secretValue.trim() && !(editingAccount && sameMethod && editingAccount.credential_configured)) {
      return "请粘贴 ChatGPT Access Token。";
    }
    if (proxyEnabled && !proxyAddress.trim()) return "启用 SOCKS5 后必须填写代理地址。";
    return null;
  };

  const accountPayload = ({ id, providerName, aliasValue, method, secretValue, globalWarning, warningValue, proxyEnabled, proxyAddress, proxyUser, proxyPass }) => ({
    ...(id ? { id } : {}),
    provider: providerName,
    alias: aliasValue.trim(),
    auth_method: method,
    ...(method === "cookie" && secretValue.trim() ? { cookie: secretValue.trim() } : {}),
    ...(method === "access_token" && secretValue.trim() ? { access_token: secretValue.trim() } : {}),
    use_global_warning: globalWarning,
    warning_percent: globalWarning ? undefined : Number(warningValue),
    use_socks5_proxy: providerName === "chatgpt" && proxyEnabled,
    ...(providerName === "chatgpt" && proxyEnabled ? {
      proxy_url: proxyAddress.trim(),
      proxy_username: proxyUser.trim(),
      ...(proxyPass ? { proxy_password: proxyPass } : {}),
    } : {}),
  });

  const handleSave = async () => {
    const validationError = validateAccount({
      providerName: provider,
      aliasValue: alias,
      method: selectedAuth,
      secretValue: secret,
      globalWarning: useGlobalWarning,
      warningValue: warningPercent,
      proxyEnabled: provider === "chatgpt" && useProxy,
      proxyAddress: proxyUrl,
    });
    if (validationError) return setError(validationError);
    setSaving(true);
    setError(null);
    try {
      await saveAccount(accountPayload({
        providerName: provider,
        aliasValue: alias,
        method: selectedAuth,
        secretValue: secret,
        globalWarning: useGlobalWarning,
        warningValue: warningPercent,
        proxyEnabled: useProxy,
        proxyAddress: proxyUrl,
        proxyUser: proxyUsername,
        proxyPass: proxyPassword,
      }));
      setAlias("");
      setSecret("");
      setUseProxy(false);
      setProxyPassword("");
      setUseGlobalWarning(true);
      await onChanged();
    } catch (e) {
      setError(e.message);
    } finally {
      setSaving(false);
    }
  };

  const openEdit = (account) => {
    setEditing(account);
    setEditAlias(account.alias);
    setEditSecret("");
    setEditAuthMethod(account.auth_method || "cookie");
    setEditUseProxy(Boolean(account.proxy_enabled));
    setEditProxyUrl(account.proxy_url || "socks5h://127.0.0.1:2080");
    setEditProxyUsername(account.proxy_username || "");
    setEditProxyPassword("");
    setEditUseGlobal(account.warning_percent == null);
    setEditWarningPercent(account.warning_percent ?? DEFAULT_WARNING);
    setEditError(null);
  };

  useEffect(() => {
    if (editAccount) openEdit(editAccount);
  }, [editAccount]);

  const closeEdit = () => {
    if (saving) return;
    setEditing(null);
    setEditError(null);
    onEditClosed?.();
  };

  const handleUpdate = async () => {
    const method = editing.provider === "opencode" ? "cookie" : editAuthMethod;
    const validationError = validateAccount({
      providerName: editing.provider,
      aliasValue: editAlias,
      method,
      secretValue: editSecret,
      globalWarning: editUseGlobal,
      warningValue: editWarningPercent,
      proxyEnabled: editing.provider === "chatgpt" && editUseProxy,
      proxyAddress: editProxyUrl,
      editingAccount: editing,
    });
    if (validationError) return setEditError(validationError);
    setSaving(true);
    setEditError(null);
    try {
      await saveAccount(accountPayload({
        id: editing.id,
        providerName: editing.provider,
        aliasValue: editAlias,
        method,
        secretValue: editSecret,
        globalWarning: editUseGlobal,
        warningValue: editWarningPercent,
        proxyEnabled: editUseProxy,
        proxyAddress: editProxyUrl,
        proxyUser: editProxyUsername,
        proxyPass: editProxyPassword,
      }));
      setEditing(null);
      await onChanged();
      onEditClosed?.();
    } catch (e) {
      setEditError(e.message);
    } finally {
      setSaving(false);
    }
  };

  const handleRemove = async (account) => {
    if (!window.confirm(`确定移除“${account.alias}”吗？`)) return;
    setSaving(true);
    setError(null);
    try {
      await removeAccount(account.id);
      await onChanged();
    } catch (e) {
      setError(e.message);
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="add-provider compact-page">
      <header className="page-title">
        <h1>添加供应商账号</h1>
        <p>支持 OpenCode 与 ChatGPT，同一供应商可以添加多个账号。</p>
      </header>

      {accounts.length > 0 && (
        <section className="account-list">
          <div className="section-label">已添加账号</div>
          {accounts.map((account) => (
            <div className="account-row" key={account.id}>
              <div>
                <strong>{account.alias}</strong>
                <span>
                  {account.provider === "chatgpt" ? "ChatGPT" : "OpenCode"} · {authLabel(account)}
                  {account.proxy_enabled ? " · SOCKS5" : ""} · {account.warning_percent == null ? "使用全局预警" : `剩余 ${account.warning_percent}% 预警`}
                </span>
              </div>
              <div className="account-actions">
                <button className="text-btn" onClick={() => openEdit(account)}>编辑</button>
                <button className="text-btn danger-text" onClick={() => handleRemove(account)}>移除</button>
              </div>
            </div>
          ))}
        </section>
      )}

      <section className="provider-form compact-form">
        <div className="field-row">
          <label className="field">
            <span>供应商</span>
            <select value={provider} onChange={(event) => handleProviderChange(event.target.value)}>
              <option value="opencode">OpenCode</option>
              <option value="chatgpt">ChatGPT</option>
            </select>
          </label>
          <label className="field">
            <span>账号别名</span>
            <input value={alias} onChange={(event) => setAlias(event.target.value)} placeholder="例如：工作账号" maxLength={40} />
          </label>
        </div>

        <WarningFields useGlobal={useGlobalWarning} setUseGlobal={setUseGlobalWarning} percent={warningPercent} setPercent={setWarningPercent} />

        {provider === "opencode" ? (
          <label className="field">
            <span>Cookie</span>
            <textarea value={secret} onChange={(event) => setSecret(event.target.value)} placeholder="auth=...; oc_locale=zh" rows={5} autoComplete="off" spellCheck={false} />
          </label>
        ) : (
          <>
            <ChatGptAuthFields authMethod={authMethod} setAuthMethod={(value) => { setAuthMethod(value); setSecret(""); }} secret={secret} setSecret={setSecret} />
            <ProxyFields enabled={useProxy} setEnabled={setUseProxy} url={proxyUrl} setUrl={setProxyUrl} username={proxyUsername} setUsername={setProxyUsername} password={proxyPassword} setPassword={setProxyPassword} />
          </>
        )}

        <p className="hint">
          {provider === "opencode"
            ? "自动读取 Go 用量与 Zen 余额。Cookie 仅保存在本机。"
            : "显示 ChatGPT 接口实际返回的额度周期。凭证仅保存在本机。"}
        </p>
        {error && <div className="banner error">{error}</div>}
        <div className="form-actions">
          <button className="primary-btn" onClick={handleSave} disabled={saving}>{saving ? "添加中…" : "添加账号"}</button>
          {accounts.length > 0 && <button className="ghost-btn" onClick={onOpenDashboard}>返回用量</button>}
        </div>
      </section>

      {editing && (
        <div className="settings open" onClick={closeEdit}>
          <section className="modal edit-account-modal" onClick={(event) => event.stopPropagation()}>
            <header className="modal-title">
              <h2>编辑 {editing.provider === "chatgpt" ? "ChatGPT" : "OpenCode"} 账号</h2>
              <p>修改别名、登录凭证、代理或账号预警设置。</p>
            </header>
            <label className="field">
              <span>账号别名</span>
              <input value={editAlias} onChange={(event) => setEditAlias(event.target.value)} maxLength={40} autoFocus />
            </label>
            <WarningFields useGlobal={editUseGlobal} setUseGlobal={setEditUseGlobal} percent={editWarningPercent} setPercent={setEditWarningPercent} />
            {editing.provider === "opencode" ? (
              <label className="field">
                <span>Cookie</span>
                <textarea value={editSecret} onChange={(event) => setEditSecret(event.target.value)} placeholder="留空表示保持当前 Cookie" rows={5} autoComplete="off" spellCheck={false} />
              </label>
            ) : (
              <>
                <ChatGptAuthFields authMethod={editAuthMethod} setAuthMethod={(value) => { setEditAuthMethod(value); setEditSecret(""); }} secret={editSecret} setSecret={setEditSecret} editing />
                <ProxyFields enabled={editUseProxy} setEnabled={setEditUseProxy} url={editProxyUrl} setUrl={setEditProxyUrl} username={editProxyUsername} setUsername={setEditProxyUsername} password={editProxyPassword} setPassword={setEditProxyPassword} editing />
              </>
            )}
            {editError && <div className="banner error">{editError}</div>}
            <div className="modal-actions">
              <button className="ghost-btn" onClick={closeEdit} disabled={saving}>取消</button>
              <button className="primary-btn" onClick={handleUpdate} disabled={saving}>{saving ? "保存中…" : "保存修改"}</button>
            </div>
          </section>
        </div>
      )}
    </div>
  );
}
