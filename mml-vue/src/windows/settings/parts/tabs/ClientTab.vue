<script setup lang="ts">
// 设置窗口 · 客户端设置标签：服务器 / MOTD / 登录方式锁定 / 实例锁定 / 自定义主页面 / 游戏标题
//
// 游戏标题那组的数据属于 `window`，由 useSettingsLaunch 持有，所以这里额外接一个 `win`。
// 窗口外观（材质 / 透明度）属 gui_config.client，但显示在界面页，见 UiTab。
import { computed, nextTick, ref, watch } from "vue";
import { t } from "../../../../lib/i18n";
import BaseButton from "../../../../components/ui/BaseButton.vue";
import BaseModal from "../../../../components/ui/BaseModal.vue";
import BaseSwitch from "../../../../components/ui/BaseSwitch.vue";
import GlyphIcon from "../../../../components/ui/GlyphIcon.vue";
import NumberStepper from "../../../../components/ui/NumberStepper.vue";
import InstanceSelect from "../../../../components/InstanceSelect.vue";
import SettingsGroup from "../SettingsGroup.vue";
import { selectedInstance } from "../../../../lib/settings";
import { customHomeUpdate, manualCustomHomeUpdate } from "../../../../lib/customHomeUpdate";
import { openWindow } from "../../../../windows/windowManager";
import type { useSettingsClient } from "../../composables/useSettingsClient";
import type { WindowSettingDto } from "../../../../lib/bindings";

const props = defineProps<{
  /** 客户端设置标签的状态与保存方法，来自 useSettingsClient */
  settings: ReturnType<typeof useSettingsClient>;
  /** 游戏窗口设置（游戏标题三开关与标题文字） */
  win: WindowSettingDto | null;
  /** 需要高亮脉冲的分组 id（搜索命中） */
  flashGroup?: string;
}>();

const emit = defineEmits<{
  /** 游戏窗口设置有改动；整份抛给 SettingsWindow 再走防抖保存 */
  (e: "update:win", value: WindowSettingDto): void;
}>();

/**
 * 改游戏窗口设置里的一个字段
 *
 * 组件的 `win` 是只读的，改动经 `update:win` 交给父级那份可写状态。
 *
 * - `key`: 字段名
 * - `value`: 新值
 */
function updateWindow<K extends keyof WindowSettingDto>(key: K, value: WindowSettingDto[K]) {
  if (props.win) emit("update:win", { ...props.win, [key]: value });
}

const {
  client,
  applyClient,
  serverAddr,
  pickMusicFile,
  programIcon,
  pickProgramIcon,
  clearProgramIcon,
  loginTypeLabel,
  addLockType,
  addLockName,
  addLockServer,
  addLockHasServer,
  addLockOptions,
  addLock,
  removeLock,
  lockServerError,
  lockServerPlaceholder,
  checkLockServerUuid,
  lockInstances,
  lockMissingUuids,
  addLockInstance,
  removeLockInstance,
  clearLockInstances,
  customHome,
  importingCustomHome,
  customHomeState,
  importCustomHome,
  removeCustomHome,
  setClientLock,
  clearClientLock,
} = props.settings;

/** 实例锁定多选列表的行：现有实例在前，已丢失的锁定 uuid 占位在后 */
const lockChoices = computed(() => [
  ...lockInstances.value.map((inst) => ({
    uuid: inst.uuid,
    name: inst.name,
    meta: `${inst.version} · ${t(`add.loader.${inst.loader}`)}`,
    missing: false,
  })),
  ...lockMissingUuids.value.map((uuid) => ({
    uuid,
    name: t("winSettings.instanceLockMissing"),
    meta: uuid,
    missing: true,
  })),
]);

/** 添加锁定实例弹窗：是否打开 + 下拉里选中的实例 uuid */
const lockAddOpen = ref(false);
const lockAddUuid = ref("");

/** 还没锁定的现有实例：弹窗下拉的候选 */
const lockAddChoices = computed(() =>
  lockInstances.value.filter((inst) => !client.value.lockInstances.includes(inst.uuid)),
);

// 实例在别处被删 / 被锁后，旧选中项不能继续留在下拉里
watch(lockAddChoices, (list) => {
  if (lockAddUuid.value && !list.some((inst) => inst.uuid === lockAddUuid.value)) {
    lockAddUuid.value = "";
  }
});

/** 打开添加锁定实例弹窗 */
function openLockAdd() {
  lockAddUuid.value = "";
  lockAddOpen.value = true;
}

/** 确认添加弹窗里选中的实例 */
function confirmLockAdd() {
  if (!lockAddChoices.value.some((inst) => inst.uuid === lockAddUuid.value)) return;
  addLockInstance(lockAddUuid.value);
  lockAddOpen.value = false;
  lockAddUuid.value = "";
}

/**
 * 点「立即检查」：输入框是 change 才落盘，先提交地址，再拉清单。
 * 有更新时全局升级弹窗自己开始下载，没有更新只弹一句"已是最新"。
 */
async function checkCustomHomeUpdate() {
  client.value.customHomeUrl = client.value.customHomeUrl.trim();
  await applyClient();
  await manualCustomHomeUpdate();
}


/** 锁定客户端设置的密码弹窗 */
const lockOpen = ref(false);
const lockPassword = ref("");
const lockConfirm = ref("");
const lockError = ref("");

/** 密码弹窗的第一格：打开即聚焦，少点一下 */
const lockInput = ref<HTMLInputElement | null>(null);
watch(lockOpen, async (open) => {
  if (!open) return;
  await nextTick();
  lockInput.value?.focus();
});

/** 打开设置 / 修改密码弹窗 */
function openLock() {
  lockPassword.value = "";
  lockConfirm.value = "";
  lockError.value = "";
  lockOpen.value = true;
}

/** 校验两次输入后调用命令锁定 */
async function saveLock() {
  if (!lockPassword.value) {
    lockError.value = t("winSettings.clientLockWrong");
    return;
  }
  if (lockPassword.value !== lockConfirm.value) {
    lockError.value = t("winSettings.clientLockMismatch");
    return;
  }
  try {
    await setClientLock(lockPassword.value);
    lockOpen.value = false;
  } catch {
    /* 错误提示已由 composable 弹出 */
  }
}

/** 解除锁定，清掉密码哈希 */
async function clearLock() {
  try {
    await clearClientLock();
  } catch {
    /* 错误提示已由 composable 弹出 */
  }
}

/** 是否处于 .minecraft 兼容模式：兼容模式不导出服务器包（实例与版本目录一一对应，包结构不适用） */
const compatMode = computed(() => props.settings.experimental.value.minecraftFolderCompat);

/** 打开服务器包导出窗口：带上主页面当前选中的实例，没选就让窗口里自己挑 */
function openServerPack() {
  if (compatMode.value) return;
  openWindow("server_pack", selectedInstance.value ? { uuid: selectedInstance.value } : undefined);
}

/** 服务器信息校验失败时把焦点落到那个输入框（"就地标红并聚焦"） */
const lockServerInput = ref<HTMLInputElement | null>(null);
watch(lockServerError, async (msg) => {
  if (!msg) return;
  await nextTick();
  lockServerInput.value?.focus();
});
</script>

<template>
  <SettingsGroup id="servers" title-key="winSettings.secServers" :flash="flashGroup === 'servers'">
    <!-- 服务器地址：自动进服与 MOTD 显示共用 -->
    <label class="field-label" for="set-server-address">{{ t("winSettings.serverAddress") }}</label>
    <input id="set-server-address" v-model="serverAddr" class="field-input" spellcheck="false" autocomplete="off"
      placeholder="mc.example.com:25565" v-tip="t('winSettings.serverAddressHint')"
        @change="applyClient" />
    <p class="field-desc">{{ t("winSettings.serverAddressHint") }}</p>

    <!-- 自动进服：启动时自动进入上面配置的服务器 -->
    <div class="switch-row">
      <div class="switch-text">
        <span class="switch-label">{{ t("winSettings.autoJoin") }}</span>
        <span class="switch-state">{{ t("winSettings.autoJoinDesc") }}</span>
      </div>
      <BaseSwitch v-model="client.autoJoin" @update:model-value="applyClient" />
    </div>

    <!-- MOTD 卡片显示与刷新间隔 -->
    <div class="switch-row">
      <div class="switch-text">
        <span class="switch-label">{{ t("winSettings.motdCard") }}</span>
        <span class="switch-state">{{ t("winSettings.motdCardDesc") }}</span>
      </div>
      <BaseSwitch v-model="client.motdCard" @update:model-value="applyClient" />
    </div>
    <div class="switch-row" :class="{ dim: !client.motdCard }">
      <div class="switch-text">
        <span class="switch-label">{{ t("winSettings.motdInterval") }}</span>
        <span class="switch-state">{{ t("winSettings.motdIntervalDesc") }}</span>
      </div>
      <NumberStepper v-model="client.motdInterval" :min="5" :max="600" @update:model-value="applyClient" />
    </div>

  </SettingsGroup>

  <SettingsGroup id="loginLock" title-key="winSettings.secLoginLock" :flash="flashGroup === 'loginLock'">
    <p class="field-desc">{{ t("winSettings.loginLockDesc") }}</p>
    <!-- 总开关：关闭时锁定列表不生效 -->
    <div class="switch-row">
      <div class="switch-text">
        <span class="switch-label">{{ t("winSettings.loginLockOn") }}</span>
      </div>
      <BaseSwitch v-model="client.loginLockOn" @update:model-value="applyClient" />
    </div>
    <!-- 已锁定的条目（总开关打开时才可编辑）：一条一行，类型为主、名称与地址为辅，右侧图标键移除 -->
    <template v-if="client.loginLockOn">
      <div v-if="client.loginLock.length" class="lock-list">
        <!-- 同一种登录方式可以按不同服务器重复添加，键要带上服务器，不能只用 ty -->
        <div v-for="(e, i) in client.loginLock" :key="`${e.ty}|${e.server}`" class="lock-item">
          <span class="lock-item-type">{{ loginTypeLabel(e.ty) }}</span>
          <span v-if="e.name || e.server" class="lock-item-meta">
            <template v-if="e.name">{{ e.name }}</template>
            <template v-if="e.name && e.server"><span class="lock-item-dot">·</span></template>
            <template v-if="e.server">{{ e.server }}</template>
          </span>
          <button class="ui-btn-icon lock-item-del" :aria-label="t('winSettings.loginLockRemove')"
            v-tip="t('winSettings.loginLockRemove')" @click="removeLock(i)">
            <GlyphIcon name="close" :size="13" />
          </button>
        </div>
      </div>
      <!-- 空状态：开着总开关但一条都没加时，别让下面直接跟"添加行"显得断片 -->
      <p v-else class="field-desc">{{ t("winSettings.loginLockEmpty") }}</p>
      <label class="field-label" for="lock-add-type">{{ t("winSettings.loginLockAddTitle") }}</label>
      <!-- 添加条目：选类型；外置登录 / 自定义皮肤站 / 统一通行证必须填服务器信息，可重复添加不同地址 -->
      <div class="lock-add" :class="{ 'lock-add-simple': !addLockHasServer }">
        <select id="lock-add-type" v-model="addLockType" class="field-select lock-add-type">
          <option v-for="ty in addLockOptions" :key="ty" :value="ty">
            {{ loginTypeLabel(ty) }}
          </option>
        </select>
        <input v-if="addLockHasServer" v-model="addLockName" class="field-input lock-add-name" spellcheck="false"
          autocomplete="off" :placeholder="t('winSettings.lockModelName')"
          :aria-label="t('winSettings.lockModelName')" />
        <input v-if="addLockHasServer" :ref="(el) => (lockServerInput = el as HTMLInputElement | null)"
          v-model="addLockServer" class="field-input lock-add-server" :class="{ 'lock-server-error': lockServerError }"
          spellcheck="false" autocomplete="off" :placeholder="lockServerPlaceholder"
          :aria-label="lockServerPlaceholder" @input="lockServerError = ''"
          @blur="checkLockServerUuid" />
        <BaseButton size="sm" variant="accent" class="lock-add-btn" @click="addLock">
          <GlyphIcon name="plus" :size="13" /> {{ t("winSettings.loginLockAdd") }}
        </BaseButton>
      </div>
      <p v-if="lockServerError" class="lock-server-hint">{{ lockServerError }}</p>
    </template>
  </SettingsGroup>

  <SettingsGroup id="instanceLock" title-key="winSettings.secInstanceLock" :flash="flashGroup === 'instanceLock'">
    <p class="field-desc">{{ t("winSettings.instanceLockDesc") }}</p>
    <div class="switch-row">
      <div class="switch-text">
        <span class="switch-label">{{ t("winSettings.instanceLockOn") }}</span>
      </div>
      <BaseButton v-if="client.lockInstances.length" size="sm" @click="clearLockInstances">
        {{ t("winSettings.instanceLockClear") }}
      </BaseButton>
    </div>
    <!-- 已锁定的实例：一条一行，右侧图标键移除；实例已不存在也留一行好删掉 -->
    <div v-if="lockChoices.length" class="lock-list lock-instance-list">
      <div v-for="item in lockChoices" :key="item.uuid" class="lock-item lock-instance-item"
        :class="{ 'is-missing': item.missing }">
        <span class="lock-item-type">{{ item.name }}</span>
        <span class="lock-item-meta">{{ item.meta }}</span>
        <button class="ui-btn-icon lock-item-del" :aria-label="t('winSettings.loginLockRemove')"
          v-tip="t('winSettings.loginLockRemove')" @click="removeLockInstance(item.uuid)">
          <GlyphIcon name="close" :size="13" />
        </button>
      </div>
    </div>
    <p v-else class="field-hint">
      {{ lockInstances.length ? t("winSettings.instanceLockEmpty") : t("winSettings.instanceLockNoInstances") }}
    </p>

    <!-- 添加条目：弹窗里用带搜索的 InstanceSelect 挑一个还没锁定的实例 -->
    <template v-if="lockInstances.length">
      <label class="field-label" for="instance-lock-add">{{ t("winSettings.instanceLockAddTitle") }}</label>
      <div class="lock-add">
        <BaseButton id="instance-lock-add" size="sm" variant="accent" class="lock-add-btn"
          :disabled="!lockAddChoices.length" @click="openLockAdd">
          <GlyphIcon name="plus" :size="13" /> {{ t("winSettings.instanceLockAdd") }}
        </BaseButton>
      </div>
      <p v-if="!lockAddChoices.length" class="field-hint">{{ t("winSettings.instanceLockAddNone") }}</p>
    </template>
  </SettingsGroup>

  <SettingsGroup id="music" title-key="winSettings.secMusic" :flash="flashGroup === 'music'">
    <p class="field-desc">{{ t("winSettings.musicDesc") }}</p>

    <!-- 总开关：关掉就停播，标题栏那枚入口也不显示 -->
    <div class="switch-row">
      <div class="switch-text">
        <span class="switch-label">{{ t("winSettings.musicOn") }}</span>
        <span class="switch-state">{{ t("winSettings.musicOnDesc") }}</span>
      </div>
      <BaseSwitch v-model="client.musicOn" @update:model-value="applyClient" />
    </div>

    <!-- 来源：本地文件或 http(s) 直链；填完回车 / 失焦才落盘，别每敲一个字存一次 -->
    <label class="field-label" for="set-music-source">{{ t("winSettings.musicSource") }}</label>
    <div class="path-row">
      <input id="set-music-source" v-model="client.musicSource" class="field-input" spellcheck="false" autocomplete="off"
        :placeholder="t('winSettings.musicSourcePlaceholder')" @change="applyClient" />
      <BaseButton size="sm" @click="pickMusicFile">{{ t("winSettings.musicPick") }}</BaseButton>
    </div>
    <p class="field-desc">{{ t("winSettings.musicSourceDesc") }}</p>

  </SettingsGroup>

  <SettingsGroup id="customHome" title-key="winSettings.secCustomHome" :flash="flashGroup === 'customHome'">
    <div class="switch-row">
      <div class="switch-text">
        <span class="switch-label">{{ t("winSettings.customHomeOn") }}</span>
        <span class="switch-state">{{ t("winSettings.customHomeOnDesc") }}</span>
      </div>
      <BaseSwitch v-model="client.customHome" @update:model-value="applyClient" />
    </div>
    <div class="custom-home-row">
      <BaseButton size="sm" :disabled="importingCustomHome || customHomeUpdate.phase === 'downloading'"
        @click="importCustomHome">
        {{ t("winSettings.customHomeImport") }}
      </BaseButton>
      <BaseButton size="sm" variant="danger"
        :disabled="!customHome?.installed || customHomeUpdate.phase === 'downloading'" @click="removeCustomHome">
        {{ t("winSettings.customHomeRemove") }}
      </BaseButton>
      <span class="custom-home-state">{{ customHomeState }}</span>
    </div>

    <!-- 网络升级：服务器包可以只带地址，玩家端按它拉包；地址落盘后才允许点拉取 -->
    <label class="field-label" for="set-custom-home-url">{{ t("winSettings.customHomeUrl") }}</label>
    <div class="path-row">
      <input id="set-custom-home-url" v-model="client.customHomeUrl" class="field-input" spellcheck="false"
        autocomplete="off" :placeholder="t('winSettings.customHomeUrlPlaceholder')" @change="applyClient" />
      <BaseButton size="sm" :disabled="customHomeUpdate.phase === 'downloading' || !client.customHomeUrl.trim()"
        @click="checkCustomHomeUpdate">
        {{ customHomeUpdate.phase === "downloading" ? t("winSettings.customHomeUpdating") : t("winSettings.customHomeUpdate") }}
      </BaseButton>
    </div>
    <p class="field-desc">{{ t("winSettings.customHomeUrlDesc") }}</p>

    <div class="switch-row" :class="{ dim: !client.customHomeUrl.trim() }">
      <div class="switch-text">
        <span class="switch-label">{{ t("winSettings.customHomeAutoUpdate") }}</span>
        <span class="switch-state">{{ t("winSettings.customHomeAutoUpdateDesc") }}</span>
      </div>
      <BaseSwitch v-model="client.customHomeAutoUpdate" :disabled="!client.customHomeUrl.trim()"
        @update:model-value="applyClient" />
    </div>

    <!-- 导入中提示：导入只是校验 + 复制压缩包，通常瞬间完成，所以没有进度百分比 -->
    <div v-if="importingCustomHome" class="java-progress">
      <span class="java-progress-label">{{ t("winSettings.customHomeImporting") }}</span>
      <div class="java-progress-track">
        <div class="java-progress-fill is-roll" />
      </div>
    </div>
  </SettingsGroup>

  <!-- 程序图标：换掉任务栏 / 托盘 / Alt+Tab 的图标；图片复制进运行目录，服务器包会一起带上 -->
  <SettingsGroup id="programIcon" title-key="winSettings.secProgramIcon" :flash="flashGroup === 'programIcon'">
    <p class="field-desc">{{ t("winSettings.programIconDesc") }}</p>
    <div class="program-icon-row">
      <div class="program-icon-preview">
        <img v-if="programIcon" :src="programIcon" alt="" />
        <GlyphIcon v-else name="image" :size="22" />
      </div>
      <BaseButton size="sm" @click="pickProgramIcon">{{ t("winSettings.programIconPick") }}</BaseButton>
      <BaseButton v-if="programIcon" size="sm" variant="danger" @click="clearProgramIcon">
        {{ t("winSettings.programIconClear") }}
      </BaseButton>
    </div>
  </SettingsGroup>

  <!-- 游戏标题：游戏窗口标题栏的自定义文字，全局默认值；数据属于 window 设置 -->
  <SettingsGroup v-if="win" id="gameTitle" title-key="winSettings.secGameTitle" :flash="flashGroup === 'gameTitle'">
    <div class="switch-list">
      <div class="switch-row">
        <span>{{ t("winSettings.editTitle") }}</span>
        <BaseSwitch :model-value="win.editTitle" @update:model-value="updateWindow('editTitle', $event)" />
      </div>
      <!-- 随机 / 循环标题都建立在「自定义窗口标题」之上：总开关关着时只保留状态，不可操作 -->
      <div class="switch-row" :class="{ dim: !win.editTitle }">
        <span>{{ t("winSettings.randomTitle") }}</span>
        <BaseSwitch :model-value="win.randomTitle" :disabled="!win.editTitle"
          @update:model-value="updateWindow('randomTitle', $event)" />
      </div>
      <div class="switch-row" :class="{ dim: !win.editTitle }">
        <span>{{ t("winSettings.cycleTitle") }}</span>
        <BaseSwitch :model-value="win.cycleTitle" :disabled="!win.editTitle"
          @update:model-value="updateWindow('cycleTitle', $event)" />
      </div>
    </div>
    <!-- 游戏窗口标题由 coloryrasm 在游戏内改，没装就看不到效果 -->
    <p v-if="win.editTitle" class="tip-note">
      {{ t("winSettings.gameTitleAsm") }}
    </p>
    <template v-if="win.editTitle">
      <label class="field-label" for="set-game-title">{{ t("winSettings.gameTitle") }}</label>
      <input id="set-game-title" :value="win.gameTitle" class="field-input" spellcheck="false" autocomplete="off"
        @input="updateWindow('gameTitle', ($event.target as HTMLInputElement).value)" />
    </template>
    <template v-if="win.editTitle && win.cycleTitle">
      <span class="field-label">{{ t("winSettings.titleDelay") }}</span>
      <NumberStepper :model-value="win.titleDelay" :min="100" :max="600000" :step="100"
        @update:model-value="updateWindow('titleDelay', $event)" />
    </template>
  </SettingsGroup>

  <!-- 锁定客户端设置：锁定后设置页隐藏本页，需要密码才能进来 -->
  <SettingsGroup id="clientLock" title-key="winSettings.secClientLock" :flash="flashGroup === 'clientLock'">
    <p class="field-desc">{{ t("winSettings.clientLockDesc") }}</p>
    <div class="switch-row">
      <div class="switch-text">
        <span class="switch-label">
          {{ client.lockClient ? t("winSettings.clientLockOn") : t("winSettings.clientLockOff") }}
        </span>
      </div>
      <BaseButton size="sm" @click="openLock">
        {{ client.lockClient ? t("winSettings.clientLockChange") : t("winSettings.clientLockSet") }}
      </BaseButton>
    </div>
    <BaseButton v-if="client.lockClient" size="sm" variant="danger" @click="clearLock">
      {{ t("winSettings.clientLockClear") }}
    </BaseButton>
  </SettingsGroup>

  <!-- 服务器包：把实例与启动器配置打成可分发的一包，玩家导入后重载并进入该实例 -->
  <SettingsGroup id="serverPack" title-key="winSettings.secServerPack" :flash="flashGroup === 'serverPack'">
    <p class="field-desc">{{ t("winSettings.serverPackDesc") }}</p>
    <p v-if="compatMode" class="field-hint">{{ t("winSettings.serverPackCompatOff") }}</p>
    <BaseButton size="sm" variant="accent" :disabled="compatMode" @click="openServerPack">
      {{ t("winSettings.serverPackExport") }}
    </BaseButton>
  </SettingsGroup>

  <!-- 设置 / 修改解锁密码 -->
  <BaseModal v-if="lockOpen" :title="t('winSettings.clientLockSet')" @close="lockOpen = false">
    <p v-if="!client.loginLockOn || !client.lockInstances.length" class="modal-text">
      {{ t("winSettings.clientLockNoLockHint") }}
    </p>
    <label class="field-label" for="set-client-lock-password">{{ t("winSettings.clientLockPassword") }}</label>
    <input id="set-client-lock-password" ref="lockInput" v-model="lockPassword" class="field-input" type="password"
      spellcheck="false" autocomplete="new-password" />
    <label class="field-label" for="set-client-lock-confirm">{{ t("winSettings.clientLockConfirm") }}</label>
    <input id="set-client-lock-confirm" v-model="lockConfirm" class="field-input" type="password" spellcheck="false"
      autocomplete="new-password" @keyup.enter="saveLock" />
    <p v-if="lockError" class="error-text">{{ lockError }}</p>
    <div class="modal-actions">
      <BaseButton @click="lockOpen = false">{{ t("actions.cancel") }}</BaseButton>
      <BaseButton variant="primary" @click="saveLock">{{ t("winSettings.clientLockSet") }}</BaseButton>
    </div>
  </BaseModal>

  <!-- 实例锁定 · 添加条目：在带搜索的实例下拉里挑一个，确认后加入锁定列表 -->
  <BaseModal v-if="lockAddOpen" :title="t('winSettings.instanceLockAddTitle')" :width="380" :closable="false"
    @close="lockAddOpen = false">
    <p class="field-desc">{{ t("winSettings.instanceLockAddHint") }}</p>
    <InstanceSelect :instances="lockAddChoices" :model-value="lockAddUuid"
      :placeholder="t('launch.selectInstance')" @update:model-value="lockAddUuid = $event" />
    <div class="modal-actions">
      <BaseButton @click="lockAddOpen = false">{{ t("actions.cancel") }}</BaseButton>
      <BaseButton variant="primary" :disabled="!lockAddUuid" @click="confirmLockAdd">
        {{ t("winSettings.loginLockAdd") }}
      </BaseButton>
    </div>
  </BaseModal>

</template>

<style scoped>
/* 实例锁定：条目沿用登录锁定的 lock-item 外观，长列表自己滚 */
.lock-instance-list {
  max-height: 280px;
  overflow-y: auto;
  padding-right: 2px;
}

.lock-instance-item.is-missing .lock-item-type {
  color: var(--red);
}
</style>
