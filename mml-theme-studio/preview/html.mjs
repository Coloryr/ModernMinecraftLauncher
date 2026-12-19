import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { watch } from 'node:fs';
import { join } from 'node:path';
import { asset, respond } from './assets.mjs';
import { INSPECTOR_SCRIPT } from './inspector.mjs';
import { text } from '../lib/messages.mjs';

// window.mml 的假实现与组件预览共用同一份源码；行首 export 去掉才能当 classic script
const MOCKS = await readFile(new URL('./mocks.mjs', import.meta.url), 'utf8');
const MOCKS_BODY = MOCKS.replace(/^export\s+/gm, '');

/**
 * 生成注入用的 window.mml
 *
 * 页面没进启动器的组件宿主，只能拿到这份纯 classic script 的假实现：
 * 命令进 createPreviewMocks，事件在本地分发，主题跟着编辑器下发的 theme-tokens 走。
 *
 * - `template`: demo 类型，只影响 Client.Topbar 的默认值
 * - `locale`: 文案语言，未识别命令的报错用
 *
 * # 返回值
 *
 * 一个 script 标签的 HTML 片段
 */
function bridgeScript(template, locale) {
  const unsupported = JSON.stringify(text(locale, 'unsupported', { command: '{command}' }));
  const lines = [
    // 页面自己已经提供了 window.mml（自建宿主）时让位，与启动器的桥接脚本一致
    "if (window.mml) return;",
    "var handlers = new Map();",
    "var themeHandlers = [];",
    "var nextId = 1;",
    "var theme = 'Dark';",
    "function emit(event, payload) {",
    "  for (var entry of handlers.values()) {",
    "    if (entry.event !== event) continue;",
    "    try { entry.callback(payload); } catch (error) { console.error('[mml] event handler error', error); }",
    "  }",
    "}",
    "var mocks = createPreviewMocks({ template: " + JSON.stringify(template) + ", notify: emit, unsupported: function (command) { return " + unsupported + ".replace('{command}', String(command)); } });",
    "function applyTheme(value) {",
    "  theme = value === 'Light' ? 'Light' : 'Dark';",
    "  document.documentElement.dataset.mmlTheme = theme;",
    "  document.documentElement.style.colorScheme = theme === 'Light' ? 'light' : 'dark';",
    "  for (var handler of themeHandlers.slice()) {",
    "    try { handler(theme); } catch (error) { console.error('[mml] theme handler error', error); }",
    "  }",
    "}",
    "window.mml = {",
    "  invoke: function (command, args) { return mocks.invoke(command, args); },",
    "  on: function (event, callback) {",
    "    var id = nextId++;",
    "    handlers.set(id, { event: String(event), callback: callback });",
    "    return function () { handlers.delete(id); };",
    "  },",
    "  onTheme: function (callback) {",
    "    themeHandlers.push(callback);",
    "    return function () { var index = themeHandlers.indexOf(callback); if (index >= 0) themeHandlers.splice(index, 1); };",
    "  },",
    "  read_custom_config: function () { return mocks.invoke('read_custom_config'); },",
    "  read_cutsom_config: function () { return mocks.invoke('read_cutsom_config'); },",
    "  write_custom_config: function (data) { return mocks.invoke('write_custom_config', { data: data }); },",
    "  account: {",
    "    list: function () { return mocks.invoke('account_get_accounts'); },",
    "    addCustom: function (options) { return mocks.invoke('account_add_custom_account', options || {}); },",
    "    setCurrent: function (uuid) { return mocks.invoke('account_set_current_account', { uuid: uuid }); },",
    "    remove: function (uuid) { return mocks.invoke('account_remove_account', { uuid: uuid }); },",
    "  },",
    "  instances: {",
    "    list: function () { return mocks.invoke('main_get_instances'); },",
    "    running: function () { return mocks.invoke('main_get_running'); },",
    "    launch: function (uuid) { return mocks.invoke('main_launch_game', { uuid: uuid }); },",
    "    stop: function (uuid) { return mocks.invoke('main_stop_game', { uuid: uuid }); },",
    "    check: function (uuid) { return mocks.invoke('main_check_launch', { uuid: uuid }); },",
    "  },",
    "  version: function () { return mocks.invoke('app_build_info'); },",
    "  openWindow: function (kind, instance) {",
    "    return mocks.invoke('window_open_window', { kind: String(kind), instance: instance === undefined || instance === null ? null : String(instance), query: null });",
    "  },",
    "  get theme() { return theme; },",
    "  ready: Promise.resolve(),",
    "};",
    "window.addEventListener('message', function (event) {",
    "  var data = event.data;",
    "  if (!data || data.__mml !== 1 || data.type !== 'theme-tokens') return;",
    "  if (data.theme === 'Dark' || data.theme === 'Light') applyTheme(data.theme);",
    "});",
  ];
  return '<script>(function(){' + MOCKS_BODY + '\n' + lines.join('\n') + '\n})();</script>';
}

/**
 * 起 HTML 预览服务
 *
 * - `root`: 项目根目录，页面从 root/src 取
 * - `template`: demo 类型
 * - `locale`: 文案语言
 *
 * # 返回值
 *
 * 访问地址与关闭函数
 */
export async function htmlPreview(root, template = 'html', locale = 'zh-CN') {
  const clients = new Set();
  const server = createServer(async (request, response) => {
    const path = new URL(request.url, 'http://127.0.0.1').pathname;
    if (path === '/__reload') {
      response.writeHead(200, { 'Content-Type': 'text/event-stream', 'Cache-Control': 'no-cache' });
      response.write(': ready\n\n');
      clients.add(response);
      request.on('close', () => clients.delete(response));
      return;
    }
    const file = await asset(join(root, 'src'), path === '/' ? 'index.html' : path.slice(1));
    // 自定义主页面整页就是内容区，元素树从 body 开始；整页 HTML 仍是整页，保持默认根
    const inspectRoot = template === 'home-html' ? 'window.__mmlInspectRoot="body";' : '';
    if (file?.mime.startsWith('text/html')) {
      // window.mml 先注入：页面自己的脚本按有没有宿主决定走真命令还是假数据
      const injection = bridgeScript(template, locale) +
        '<script>new EventSource("/__reload").onmessage=()=>location.reload();' + inspectRoot + INSPECTOR_SCRIPT + '</script>';
      file.data = Buffer.from(file.data.toString('utf8').replace(/<\/head>/i, injection + '</head>'));
    }
    respond(response, file);
  });
  const watcher = watch(join(root, 'src'), { recursive: true }, () => { for (const client of clients) client.write('data: reload\n\n'); });
  await new Promise((resolve, reject) => { server.once('error', reject); server.listen(0, '127.0.0.1', resolve); });
  return {
    url: 'http://127.0.0.1:' + server.address().port + '/',
    close: async () => { watcher.close(); for (const client of clients) client.end(); await new Promise((resolve) => server.close(resolve)); },
  };
}
