import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createPreviewMocks, TOPBAR_ITEMS } from '../preview/mocks.mjs';
import { emit, listen } from '../preview/events.mjs';

const source = await readFile(new URL('../preview/mocks.mjs', import.meta.url), 'utf8');

/** 收一份事件记录，当 notify 用 */
function recorder() {
  const events = [];
  return { events, notify: (event, payload) => events.push({ event, payload }) };
}

/** 启动器 ClientConfig 的全部字段，少一个主窗口就会在 c.motdServer.trim() 这类地方炸 */
const CLIENT_KEYS = [
  'accountCheck', 'animations', 'autoEnterSave', 'autoJoin', 'autoJoinServer', 'autoSaveNotice',
  'commandNotice', 'customCss', 'customCssOn', 'customHome', 'customHomeAutoUpdate', 'customHomeUrl',
  'customPageId', 'customPageOn', 'customPages', 'loginLock', 'loginLockOn', 'lockClient', 'lockInstances',
  'motdCard', 'motdInterval', 'motdServer', 'musicOn', 'musicSource', 'programIcon', 'topbar',
  'windowEffect', 'windowOpacity',
].sort();

test('假实现源码能直接拼进模板字符串', () => {
  // 组件预览与 HTML 预览都把这份源码塞进模板字符串：反引号、变元符加花括号、反斜杠都会打断拼接
  const backtick = String.fromCharCode(96);
  const backslash = String.fromCharCode(92);
  const interpolation = String.fromCharCode(36) + String.fromCharCode(123);
  assert.equal(source.includes(backtick), false);
  assert.equal(source.includes(backslash), false);
  assert.equal(source.includes(interpolation), false);
  // classic script 里不能留 export
  assert.doesNotMatch(source.replace(/^export\s+/gm, ''), /^export\s/m);
});

test('账户：新增自定义账户、切换当前、删除后回退', async () => {
  const { events, notify } = recorder();
  const mocks = createPreviewMocks({ notify });

  assert.deepEqual(await mocks.invoke('account_get_accounts'), { accounts: [], currentUuid: null, locked: false });

  const account = await mocks.invoke('account_add_custom_account', {
    name: 'Steve',
    uuid: '0f8fad5b-d9cb-469f-a165-70867728950e',
    accessToken: 'token',
    server: 'https://skin.example.com/',
    customType: '星野服',
  });
  assert.equal(account.userName, 'Steve');
  assert.equal(account.authType, 'custom');
  assert.equal(account.customType, '星野服');
  assert.equal(account.server, 'https://skin.example.com');
  assert.equal(account.tokenStatus, 'valid');
  assert.equal(account.canRefresh, false);
  assert.equal(account.canRelogin, false);
  assert.equal(account.canEdit, false);
  assert.match(account.loginTime, /^\d{4}-\d{2}-\d{2} \d{2}:\d{2}$/);
  assert.match(account.avatarColor, /^linear-gradient\(135deg, #[0-9a-f]{6}, #[0-9a-f]{6}\)$/);

  let view = await mocks.invoke('account_get_accounts');
  assert.equal(view.accounts.length, 1);
  assert.equal(view.currentUuid, account.uuid);
  assert.equal(events.at(-1).event, 'account-change');
  assert.equal(events.at(-1).payload, null);

  // 同一 uuid 覆盖，不叠加；当前账户仍然是它
  const again = await mocks.invoke('account_add_custom_account', {
    name: 'Steve2', uuid: account.uuid, accessToken: 'token2', server: 'https://skin.example.com',
  });
  view = await mocks.invoke('account_get_accounts');
  assert.equal(view.accounts.length, 1);
  assert.equal(view.accounts[0].userName, 'Steve2');
  assert.equal(again.customType, null);

  const other = await mocks.invoke('account_add_custom_account', {
    name: 'Alex', uuid: '11111111-2222-3333-4444-555555555555', accessToken: 'token3', server: 'https://b.example.com',
  });
  assert.equal((await mocks.invoke('account_get_accounts')).currentUuid, account.uuid);
  assert.equal(await mocks.invoke('account_set_current_account', { uuid: other.uuid }), true);
  assert.equal((await mocks.invoke('account_get_accounts')).currentUuid, other.uuid);
  assert.equal(await mocks.invoke('account_set_current_account', { uuid: 'missing' }), false);
  assert.equal((await mocks.invoke('account_get_accounts')).currentUuid, other.uuid);

  // 删掉当前账户：回退到列表里的第一个
  assert.equal(await mocks.invoke('account_remove_account', { uuid: other.uuid }), true);
  assert.equal((await mocks.invoke('account_get_accounts')).currentUuid, account.uuid);
  assert.equal(await mocks.invoke('account_remove_account', { uuid: other.uuid }), false);

  // 空串取消选择，与启动器一致
  assert.equal(await mocks.invoke('account_set_current_account', { uuid: '' }), true);
  assert.equal((await mocks.invoke('account_get_accounts')).currentUuid, null);
  assert.equal(events.filter((entry) => entry.event === 'account-change').length >= 5, true);
});

test('实例、启动与版本：空实例、命令不抛、未知命令明确报错', async () => {
  const mocks = createPreviewMocks({ unsupported: (command) => 'unsupported: ' + command });
  assert.deepEqual(await mocks.invoke('main_get_instances'), []);
  assert.deepEqual(await mocks.invoke('main_get_running'), []);
  assert.equal(await mocks.invoke('main_check_launch', { uuid: 'x' }), null);
  assert.equal(await mocks.invoke('main_launch_game', { uuid: 'x' }), undefined);
  assert.equal(await mocks.invoke('main_stop_game', { uuid: 'x' }), undefined);
  assert.equal(await mocks.invoke('window_open_window', { kind: 'settings', instance: null }), undefined);
  assert.deepEqual(await mocks.invoke('main_load_state'), { ok: true, error: null });
  const info = await mocks.invoke('app_build_info');
  assert.match(info.version, /^\d+\.\d+\.\d+$/);
  assert.equal(info.channel, 'release');
  await assert.rejects(() => mocks.invoke('some_unknown_command'), /unsupported: some_unknown_command/);
});

test('自定义存储只在内存里，读写一致', async () => {
  const mocks = createPreviewMocks();
  assert.equal(await mocks.invoke('read_custom_config'), '');
  assert.equal(await mocks.invoke('read_cutsom_config'), '');
  await mocks.invoke('write_custom_config', { data: '{"points":1}' });
  assert.equal(await mocks.invoke('read_custom_config'), '{"points":1}');
  await mocks.invoke('write_custom_config', {});
  assert.equal(await mocks.invoke('read_custom_config'), '');
});

test('客户端设置字段完整，顶栏默认全自动', () => {
  const mocks = createPreviewMocks({ template: 'page' });
  const config = mocks.clientConfig();
  assert.deepEqual(Object.keys(config).sort(), CLIENT_KEYS);
  assert.equal(config.customHome, false);
  assert.deepEqual(Object.keys(config.topbar).sort(), [...TOPBAR_ITEMS].sort());
  for (const key of TOPBAR_ITEMS) assert.equal(config.topbar[key], null);

  // 主页模板按「自定义主页面生效」推默认，显式值不写进配置
  assert.equal(createPreviewMocks({ template: 'home' }).clientConfig().customHome, true);
});

test('事件走预览的事件总线，宿主订阅者收得到', async () => {
  // 组件预览里 notify 接的就是 events.mjs 的 emit：这里按同一条链路验一遍
  const received = [];
  const offConfig = await listen('client-config-change', (event) => received.push(event.payload));
  const offAccount = await listen('account-change', (event) => received.push(event.payload));
  const mocks = createPreviewMocks({ notify: (event, payload) => void emit(event, payload) });

  mocks.setTopbar({ resource: true });
  await mocks.invoke('account_add_custom_account', {
    name: 'Steve', uuid: 'abc', accessToken: 'token', server: 'https://a.example.com',
  });
  offConfig();
  offAccount();
  mocks.setTopbar({ resource: false });

  assert.equal(received.length, 2);
  assert.equal(received[0].topbar.resource, true);
  assert.equal(received[1], null);
});

test('顶栏开关写入后广播完整客户端设置', () => {
  const { events, notify } = recorder();
  const mocks = createPreviewMocks({ notify });
  mocks.setTopbar({ account: false, stats: true, home: 'ignored' });
  assert.equal(events.length, 1);
  assert.equal(events[0].event, 'client-config-change');
  const config = events[0].payload;
  assert.deepEqual(Object.keys(config).sort(), CLIENT_KEYS);
  assert.equal(config.topbar.account, false);
  assert.equal(config.topbar.stats, true);
  // 只认布尔值，其它按自动
  assert.equal(config.topbar.home, null);
  assert.equal(config.topbar.help, null);
  const current = mocks.setTopbar(null);
  assert.equal(current.account, false);
  assert.equal(current.stats, true);
  assert.equal(events.length, 1);
});
