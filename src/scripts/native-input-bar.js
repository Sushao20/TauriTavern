// Syncs the web chat input (#send_textarea / #send_form) with the native iOS Liquid Glass input island.
import { subscribeWindowSnapshot } from './util/window-layout.js';

let invoke = null;
let active = false;
let scheduled = false;
let lastObservedWebText = '';
let lastPublishedKey = null;
let wandItemElements = new Map();
let qrItemElements = new Map();
const observedShadowRoots = new WeakSet();
let rootObserver = null;
let hiddenRecoveryTimer = 0;

const IGNORED_BODY_IDS = new Set([
    'sheld',
    'top-settings-holder',
    'bg1',
    'preloader',
    'top-bar',
    'character_context_menu',
    'options',
    'extensionsMenu',
    'secrets_datalists',
]);

const FA_MODIFIER_CLASSES = new Set([
    'fa-solid',
    'fa-regular',
    'fa-brands',
    'fa-light',
    'fa-thin',
    'fa-duotone',
    'fa-fw',
    'fa-lg',
    'fa-sm',
    'fa-xs',
    'fa-xl',
    'fa-2x',
    'fa-spin',
    'fa-pulse',
    'fa-border',
    'fa-pull-left',
    'fa-pull-right',
]);

function isElementHiddenInWandMenu(el, menuRoot) {
    let node = el;
    while (node && node !== menuRoot) {
        if (node instanceof HTMLElement) {
            if (
                node.hidden
                || node.style.display === 'none'
                || node.classList.contains('displayNone')
                || getComputedStyle(node).display === 'none'
            ) {
                return true;
            }
        }
        node = node.parentElement;
    }
    return false;
}

function extractFaIconHint(el) {
    const iconEl = el.matches('[class*="fa-"]') ? el : el.querySelector('[class*="fa-"]');
    if (!(iconEl instanceof HTMLElement)) return null;
    for (const cls of iconEl.classList) {
        if (cls.startsWith('fa-') && !FA_MODIFIER_CLASSES.has(cls)) {
            return cls;
        }
    }
    return null;
}

function collectWandMenuItems() {
    const menu = document.getElementById('extensionsMenu');
    if (!(menu instanceof HTMLElement)) {
        wandItemElements.clear();
        return [];
    }

    const candidates = menu.querySelectorAll(
        '.list-group-item, .interactable, button, .extension_container > div, :scope > div:not(.extension_container)',
    );
    const items = [];
    const seenEls = new Set();
    const usedIds = new Set();
    const nextMap = new Map();

    for (const el of candidates) {
        if (!(el instanceof HTMLElement)) continue;
        if (el.classList.contains('extension_container')) continue;
        if (seenEls.has(el)) continue;

        let ancestorCollected = false;
        for (const existing of seenEls) {
            if (existing.contains(el)) {
                ancestorCollected = true;
                break;
            }
        }
        if (ancestorCollected) continue;

        if (isElementHiddenInWandMenu(el, menu)) continue;

        const rawTitle = el.querySelector('span')?.textContent
            || el.textContent
            || el.getAttribute('title')
            || el.getAttribute('aria-label')
            || '';
        const title = rawTitle.replace(/\s+/g, ' ').trim();
        if (!title) continue;

        const id = (el.id && !usedIds.has(el.id)) ? el.id : `tt_wand_${items.length}`;
        usedIds.add(id);
        seenEls.add(el);
        nextMap.set(id, el);
        items.push({
            id,
            title,
            iconHint: extractFaIconHint(el),
        });
        if (items.length >= 24) break;
    }

    wandItemElements = nextMap;
    return items;
}

function isElementHiddenInQrContainer(el, container) {
    let node = el;
    while (node && node !== container) {
        if (node instanceof HTMLElement) {
            if (
                node.hidden
                || node.style.display === 'none'
                || node.classList.contains('displayNone')
                || node.classList.contains('qr--hidden')
                || node.classList.contains('qrq-hidden-by-plugin')
                || getComputedStyle(node).display === 'none'
                || getComputedStyle(node).visibility === 'hidden'
            ) {
                return true;
            }
        }
        node = node.parentElement;
    }
    return false;
}

function collectQrItems() {
    const form = document.getElementById('send_form');
    if (!(form instanceof HTMLElement)) {
        qrItemElements.clear();
        delete document.documentElement.dataset.ttNativeQr;
        return [];
    }

    const containers = [];
    const pushContainer = (node) => {
        if (!(node instanceof HTMLElement) || containers.includes(node)) return;
        if (node.hidden || node.style.display === 'none' || node.classList.contains('displayNone')) return;
        const style = getComputedStyle(node);
        if (style.display === 'none' || style.visibility === 'hidden') return;
        if (node.querySelector('iframe, textarea, input, select, canvas')) return;
        containers.push(node);
    };

    pushContainer(document.getElementById('catgod-oracle-qrbar'));
    pushContainer(document.getElementById('qr--bar'));
    for (const child of form.children) {
        if (!(child instanceof HTMLElement)) continue;
        if (child.id === 'nonQRFormItems') continue;
        pushContainer(child);
    }

    const items = [];
    const seenEls = new Set();
    const usedIds = new Set();
    const nextMap = new Map();

    for (const container of containers) {
        const candidates = container.querySelectorAll(
            '#catgod-oracle-qr-button, .qr--button, button, .menu_button, [role="button"]',
        );
        for (const el of candidates) {
            if (!(el instanceof HTMLElement)) continue;
            if (el.id === 'qr--popoutTrigger') continue;
            if (seenEls.has(el)) continue;

            let ancestorCollected = false;
            for (const existing of seenEls) {
                if (existing.contains(el)) {
                    ancestorCollected = true;
                    break;
                }
            }
            if (ancestorCollected) continue;
            if (isElementHiddenInQrContainer(el, container)) continue;

            const rawLabel = el.querySelector('.qr--button-label')?.textContent
                || el.textContent
                || el.getAttribute('title')
                || el.getAttribute('aria-label')
                || '';
            const label = rawLabel.replace(/\s+/g, ' ').trim();
            if (!label) continue;

            const id = (el.id && !usedIds.has(el.id)) ? el.id : `tt_qr_${items.length}`;
            usedIds.add(id);
            seenEls.add(el);
            nextMap.set(id, el);

            const startsWithEmoji = /^[\p{Extended_Pictographic}]/u.test(label);
            items.push({
                id,
                label,
                iconHint: startsWithEmoji ? null : extractFaIconHint(el),
            });
            if (items.length >= 24) break;
        }
        if (items.length >= 24) break;
    }

    qrItemElements = nextMap;
    if (active && items.length > 0) {
        document.documentElement.dataset.ttNativeQr = 'true';
    } else {
        delete document.documentElement.dataset.ttNativeQr;
    }
    return items;
}

function isAnyDrawerOpen() {
    return Boolean(document.querySelector('#top-settings-holder > .drawer > .drawer-content.openDrawer'));
}

function isOtherInputFocused() {
    const activeEl = document.activeElement;
    if (!(activeEl instanceof HTMLElement)) return false;
    if (activeEl.id === 'send_textarea') return false;
    return activeEl.matches('textarea, input, [contenteditable="true"]');
}

function isElementVisiblyBlocking(el) {
    if (!el.isConnected) return false;
    const style = getComputedStyle(el);
    if (style.display === 'none' || style.visibility === 'hidden') return false;
    if (Number.parseFloat(style.opacity || '1') <= 0.05) return false;
    if (style.pointerEvents === 'none') return false;
    return true;
}

function observeBodyShadowRoots(observer) {
    if (!observer || !document.body) return;
    for (const child of document.body.children) {
        if (!(child instanceof HTMLElement) || !child.shadowRoot) continue;
        if (observedShadowRoots.has(child.shadowRoot)) continue;
        observedShadowRoots.add(child.shadowRoot);
        observer.observe(child.shadowRoot, {
            childList: true,
            subtree: true,
            attributes: true,
            attributeFilter: ['style', 'class', 'hidden', 'open'],
        });
    }
}

const CORE_CHROME_IDS = new Set([
    'sheld',
    'chat',
    'form_sheld',
    'top-settings-holder',
    'bg1',
    'top-bar',
    'toast-container',
    'options',
    'extensionsMenu',
    'character_context_menu',
    'preloader',
    'secrets_datalists',
]);

function detectOverlays() {
    const W = window.innerWidth;
    const H = window.innerHeight;
    let blocksBottom = false;
    let blocksTop = false;

    const recordRect = (rect) => {
        if (rect.width >= W * 0.5 && rect.height >= H * 0.25 && rect.bottom >= H - 110) {
            blocksBottom = true;
        }
        if (rect.width >= W * 0.72 && rect.height >= H * 0.6 && rect.top <= 110) {
            blocksTop = true;
        }
    };

    const modal = document.querySelector(':modal');
    if (modal instanceof HTMLElement) {
        blocksBottom = true;
        recordRect(modal.getBoundingClientRect());
    }

    for (const popup of document.querySelectorAll('.popup, .dialogue_popup, .shadow_popup')) {
        if (popup instanceof HTMLElement && popup.checkVisibility() && isElementVisiblyBlocking(popup)) {
            blocksBottom = true;
            recordRect(popup.getBoundingClientRect());
        }
    }

    const minWidth = W * 0.5;
    const minHeight = H * 0.25;
    const bottomEdge = H - 110;

    for (const child of document.body.children) {
        if (!(child instanceof HTMLElement)) continue;
        if (IGNORED_BODY_IDS.has(child.id)) continue;
        const tag = child.tagName;
        if (tag === 'SCRIPT' || tag === 'STYLE' || tag === 'LINK' || tag === 'TEMPLATE') continue;
        if (!child.checkVisibility()) continue;

        const style = getComputedStyle(child);
        if (style.position !== 'fixed' && style.position !== 'absolute') continue;

        // Pass-through floating layers (e.g. Meowssiah's <catgod-oracle-layer>) only block when an inner dialog is open.
        if (style.pointerEvents === 'none') {
            if (child.shadowRoot) {
                for (const dialog of child.shadowRoot.querySelectorAll('.pop.is-open, [role="dialog"]:not([hidden])')) {
                    if (!(dialog instanceof HTMLElement)) continue;
                    if (!isElementVisiblyBlocking(dialog)) continue;
                    const rect = dialog.getBoundingClientRect();
                    if (rect.width >= minWidth && rect.height >= minHeight && rect.bottom >= bottomEdge) {
                        recordRect(rect);
                    }
                }
            }
            continue;
        }

        if (!isElementVisiblyBlocking(child)) continue;
        recordRect(child.getBoundingClientRect());
    }

    // Hit-test viewport samples to catch nested or third-party full-screen overlays (e.g. 创意工坊).
    if (!blocksBottom || !blocksTop) {
        const samplePoints = [
            [W * 0.5, 96],
            [W * 0.5, H * 0.5],
            [W * 0.5, H - 56],
        ];
        const checkedNodes = new WeakSet();
        for (const [x, y] of samplePoints) {
            let hits = [];
            try {
                hits = document.elementsFromPoint(x, y) || [];
            } catch {
                continue;
            }
            for (const hit of hits) {
                let node = hit;
                while (node instanceof HTMLElement && node !== document.body && node !== document.documentElement) {
                    if (checkedNodes.has(node)) {
                        node = node.parentElement;
                        continue;
                    }
                    checkedNodes.add(node);
                    if (CORE_CHROME_IDS.has(node.id)) {
                        node = node.parentElement;
                        continue;
                    }
                    const style = getComputedStyle(node);
                    const isPositionedOverlay = style.position === 'fixed' || style.position === 'absolute';
                    const isOutsideMessage = !node.closest('.mes') || style.position === 'fixed';
                    if (isOutsideMessage && isElementVisiblyBlocking(node)) {
                        const rect = node.getBoundingClientRect();
                        const isFullscreenIframe = node.tagName === 'IFRAME'
                            && !node.closest('#chat')
                            && rect.width >= W * 0.72
                            && rect.height >= H * 0.55;
                        if (isPositionedOverlay || isFullscreenIframe) {
                            recordRect(rect);
                        }
                    }
                    node = node.parentElement;
                }
            }
        }
    }

    return { blocksBottom, blocksTop };
}

function isGenerating() {
    const mesStop = document.getElementById('mes_stop');
    if (!mesStop) return false;
    return getComputedStyle(mesStop).display !== 'none';
}

function scheduleSync(includeText) {
    if (!active || scheduled) return;
    scheduled = true;
    requestAnimationFrame(() => {
        scheduled = false;
        publishState(includeText).catch(error => console.warn('[TauriTavern] Native input bar:', error));
    });
}

async function publishState(includeText) {
    if (!invoke || !active) return;
    if (rootObserver) {
        observeBodyShadowRoots(rootObserver);
    }
    const textarea = document.getElementById('send_textarea');
    const currentText = textarea instanceof HTMLTextAreaElement ? textarea.value : '';
    const textChangedExternally = currentText !== lastObservedWebText;
    if (textChangedExternally) {
        lastObservedWebText = currentText;
    }

    const qrItems = collectQrItems();
    const drawerOpen = isAnyDrawerOpen();
    const overlays = detectOverlays();
    const visible = !drawerOpen && !isOtherInputFocused() && !overlays.blocksBottom;
    const hideTopBar = !drawerOpen && overlays.blocksTop;

    if (!visible || hideTopBar) {
        if (!hiddenRecoveryTimer) {
            hiddenRecoveryTimer = setTimeout(() => {
                hiddenRecoveryTimer = 0;
                scheduleSync(false);
            }, 350);
        }
    } else if (hiddenRecoveryTimer) {
        clearTimeout(hiddenRecoveryTimer);
        hiddenRecoveryTimer = 0;
    }

    const payload = {
        text: (includeText || textChangedExternally) ? currentText : null,
        placeholder: (textarea instanceof HTMLTextAreaElement && textarea.placeholder)
            ? textarea.placeholder
            : '输入想发送的消息，或输入 /? 获取帮助',
        generating: isGenerating(),
        visible,
        hideTopBar,
        wandItems: collectWandMenuItems(),
        qrItems,
    };

    const key = JSON.stringify(payload);
    if (key === lastPublishedKey) return;
    lastPublishedKey = key;
    try {
        await invoke('set_input_bar_state', { state: payload });
    } catch (error) {
        if (lastPublishedKey === key) lastPublishedKey = null;
        throw error;
    }
}

function syncTextToWeb(text) {
    const textarea = document.getElementById('send_textarea');
    if (!(textarea instanceof HTMLTextAreaElement)) return;
    if (textarea.value === text) return;
    lastObservedWebText = text;
    textarea.value = text;
    textarea.dispatchEvent(new Event('input', { bubbles: true }));
}

function handleNativeAction(detail) {
    const action = detail?.action;
    if (!action) return;

    if (action === 'send') {
        if (typeof detail.text === 'string') {
            syncTextToWeb(detail.text);
        }
        document.getElementById('send_but')?.click();
        scheduleSync(true);
        return;
    }

    if (action === 'stop') {
        document.getElementById('mes_stop')?.click();
        scheduleSync(false);
        return;
    }

    if (action === 'wand_item' && typeof detail.itemId === 'string') {
        const target = wandItemElements.get(detail.itemId) || document.getElementById(detail.itemId);
        if (target instanceof HTMLElement) {
            target.click();
            scheduleSync(false);
        }
        return;
    }

    if (action === 'qr_item' && typeof detail.itemId === 'string') {
        const target = qrItemElements.get(detail.itemId) || document.getElementById(detail.itemId);
        if (target instanceof HTMLElement) {
            target.click();
            scheduleSync(false);
        }
        return;
    }

    const selectorMap = {
        attach: '#file_form_input',
        author_note: '#option_toggle_AN',
        bookmark: '#option_new_bookmark',
        regenerate: '#option_regenerate',
        continue: '#option_continue',
        impersonate: '#option_impersonate',
        delete: '#option_delete_mes',
        new_chat: '#option_start_new_chat',
        manage_chats: '#option_select_chat',
        wand: '#extensionsMenuButton',
    };

    const targetSelector = selectorMap[action];
    if (targetSelector) {
        document.querySelector(targetSelector)?.click();
    }
}

function installLiquidGlassSettingsToggle(safeInvoke) {
    if (!safeInvoke) return;
    safeInvoke('get_liquid_glass_enabled')
        .then((enabled) => {
            if (typeof enabled !== 'boolean') return;

            const mountToggle = () => {
                if (document.getElementById('tt_ios_liquid_glass_toggle_row')) return;
                const container = document.getElementById('user-settings-block');
                const targetBefore = document.getElementById('user-settings-block-content');
                if (!container) return;

                const row = document.createElement('div');
                row.id = 'tt_ios_liquid_glass_toggle_row';
                row.className = 'flex-container alignitemscenter';
                row.style.margin = '6px 0 8px';

                const label = document.createElement('label');
                label.className = 'checkbox_label';
                label.htmlFor = 'tt_ios_liquid_glass_enabled';

                const checkbox = document.createElement('input');
                checkbox.id = 'tt_ios_liquid_glass_enabled';
                checkbox.type = 'checkbox';
                checkbox.checked = enabled;

                const text = document.createElement('span');
                text.textContent = '启用 iOS 液态玻璃界面（关闭后恢复原版 TauriTavern）';

                checkbox.addEventListener('change', () => {
                    const next = checkbox.checked;
                    safeInvoke('set_liquid_glass_enabled', { enabled: next }).catch((error) => {
                        console.warn('[TauriTavern] Toggle Liquid Glass:', error);
                        checkbox.checked = !next;
                    });
                });

                label.append(checkbox, text);
                row.append(label);
                if (targetBefore && targetBefore.parentElement === container) {
                    container.insertBefore(row, targetBefore);
                } else {
                    container.prepend(row);
                }
            };

            if (document.readyState === 'loading') {
                document.addEventListener('DOMContentLoaded', mountToggle, { once: true });
            } else {
                mountToggle();
            }
        })
        .catch((error) => console.warn('[TauriTavern] Query Liquid Glass support:', error));
}

export function installNativeInputBar(context) {
    invoke = context.safeInvoke;
    installLiquidGlassSettingsToggle(invoke);

    subscribeWindowSnapshot((snapshot) => {
        const isFloatingTop = snapshot.drawerBar?.edge === 'top';
        active = isFloatingTop;
        const toggleEl = document.getElementById('tt_ios_liquid_glass_enabled');
        if (toggleEl instanceof HTMLInputElement) {
            toggleEl.checked = Boolean(snapshot.drawerBar);
        }
        if (active) {
            document.documentElement.dataset.ttNativeInput = 'true';
            scheduleSync(true);
        } else {
            if (hiddenRecoveryTimer) {
                clearTimeout(hiddenRecoveryTimer);
                hiddenRecoveryTimer = 0;
            }
            delete document.documentElement.dataset.ttNativeInput;
            delete document.documentElement.dataset.ttNativeQr;
        }
    });

    window.addEventListener('tt-input-bar-text', (event) => {
        syncTextToWeb(event.detail?.text ?? '');
    });

    window.addEventListener('tt-input-bar-action', (event) => {
        handleNativeAction(event.detail);
    });

    const observer = new MutationObserver(() => {
        observeBodyShadowRoots(observer);
        scheduleSync(false);
    });
    rootObserver = observer;
    const attachObservers = () => {
        const textarea = document.getElementById('send_textarea');
        if (textarea) {
            textarea.addEventListener('input', () => scheduleSync(false));
        }
        observer.observe(document.body, {
            childList: true,
            subtree: true,
            attributes: true,
            attributeFilter: ['style', 'class', 'hidden', 'open', 'placeholder', 'data-generating'],
        });
        observeBodyShadowRoots(observer);
        document.addEventListener('focusin', () => scheduleSync(false));
        document.addEventListener('focusout', () => scheduleSync(false));
        window.addEventListener('pointerup', () => setTimeout(() => scheduleSync(false), 120), true);
        window.addEventListener('click', () => setTimeout(() => scheduleSync(false), 260), true);
        setTimeout(() => scheduleSync(false), 1500);
    };

    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', attachObservers, { once: true });
    } else {
        attachObservers();
    }
}
