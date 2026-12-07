import {fitCameraCapture} from './calibration-fit.mjs';
import {localCalibrationFov, saveStationCamera} from './station-profile.mjs';

const cornerOrder = [0, 2, 1];

export function setupSpatialCapture(feed, live, getContext) {
    const field = id => document.getElementById('spatial-' + id);
    const panel = document.getElementById('spatial');
    const height = field('height'), photo = field('photo'), canvas = field('frame');
    const back = field('back'), save = field('save'), status = field('status');
    const storageKey = feed.draftKey + '.elevated';
    let identity, samples = [], shot = null, timer = null, remaining = 0, message = '', saving = false;
    function clearShot() {
        clearInterval(timer);
        timer = null;
        shot = null;
        canvas.hidden = true;
    }
    function refresh() {
        const {capture, pixels, size, cameraId, ready} = getContext();
        const key = capture?.state === 'complete' && size && pixels.length >= 4
            ? JSON.stringify([capture.session, capture.points, size, cameraId, pixels.slice(0, 4)]) : null;
        if (key !== identity) {
            clearShot();
            identity = key;
            message = '';
            samples = [];
            try {
                const previous = JSON.parse(localStorage.getItem(storageKey));
                if (key && previous?.key === key && Array.isArray(previous.samples)
                    && previous.samples.length <= cornerOrder.length) samples = previous.samples;
            } catch {}
        }
        const complete = samples.length === cornerOrder.length;
        photo.disabled = !key || !ready || complete || timer !== null;
        height.disabled = !!shot || timer !== null;
        back.disabled = saving || (!samples.length && !shot && timer === null);
        save.disabled = saving || !key || !ready || !complete;
        const next = cornerOrder[samples.length] + 1;
        const hint = !key ? 'Nejprve označ čtyři rohy podlahy.'
            : timer !== null ? 'Roh ' + next + ' · snímek za ' + remaining + ' s'
            : shot ? 'Klikni na značku na zastaveném snímku.'
            : complete ? 'Tři značky jsou připravené k ověření.'
            : 'Postav tyč na roh ' + next + (samples.length === 2 ? ' (nezávislá kontrola).' : '.');
        const text = message ? message + ' ' + hint : hint;
        if (status.textContent !== text) status.textContent = text;
    }
    function persist() {
        try {localStorage.setItem(storageKey, JSON.stringify({key:identity, samples}));} catch {}
    }
    photo.onclick = () => {
        const cm = height.valueAsNumber;
        if (!height.reportValidity() || !Number.isFinite(cm)) return;
        clearShot();
        const original = identity;
        remaining = 8;
        message = '';
        timer = setInterval(async () => {
            if (--remaining > 0) { refresh(); return; }
            clearInterval(timer);
            // Keep the controls locked until a fresh still has arrived.
            const activeTimer = timer;
            try {
                let frame = live;
                if (feed.stillUrl) {
                    const response = await fetch(feed.stillUrl, {cache:'no-store', signal:AbortSignal.timeout(6000)});
                    if (response.status !== 200 || response.headers.get('X-Camera-Id') !== getContext().cameraId) {
                        throw Error('Snímek z vybraného objektivu není dostupný.');
                    }
                    const url = URL.createObjectURL(await response.blob());
                    try {
                        frame = new Image();
                        frame.src = url;
                        await frame.decode();
                    } finally {
                        URL.revokeObjectURL(url);
                    }
                }
                if (timer !== activeTimer || identity !== original) return;
                const {ready, size} = getContext();
                if (!ready || !size || frame.naturalWidth !== size[0] || frame.naturalHeight !== size[1]) {
                    throw Error('Obraz kamery se změnil. Zkus snímek znovu.');
                }
                canvas.width = size[0]; canvas.height = size[1];
                canvas.getContext('2d').drawImage(frame, 0, 0);
                canvas.hidden = false;
                shot = {cm};
                canvas.scrollIntoView({block:'nearest'});
            } catch {
                if (timer === activeTimer) message = 'Snímek se nepodařilo načíst. Zkontroluj kameru.';
            } finally {
                if (timer === activeTimer) timer = null;
                refresh();
            }
        }, 1000);
        refresh();
    };
    canvas.onclick = event => {
        if (!shot) return;
        const rect = canvas.getBoundingClientRect();
        const pixel = [(event.clientX - rect.left) * canvas.width / rect.width,
                       (event.clientY - rect.top) * canvas.height / rect.height];
        const [x,y,z] = getContext().capture.points[cornerOrder[samples.length]];
        samples.push({world:[x, y + shot.cm / 100, z], pixel});
        clearShot();
        persist();
        message = 'Značka uložena.';
        refresh();
    };
    back.onclick = () => {
        if (!shot && timer === null) samples.pop();
        clearShot();
        persist();
        message = '';
        refresh();
    };
    save.onclick = async () => {
        if (saving || save.disabled) return;
        const original = identity;
        saving = true;
        refresh();
        try {
            const {fitSpatialCamera} = await import('./calibration-spatial.mjs');
            const {capture,pixels,size,cameraId,horizontalFov} = getContext();
            if (!original || original !== identity || samples.length !== 3) return;
            const [width,height] = size;
            const seedFov = horizontalFov ?? localCalibrationFov(feed,{capture,cameraId,size});
            const base = fitCameraCapture({capture, pixels:pixels.slice(0,4), width,height,horizontalFov:seedFov});
            const floor = capture.points.map((world,i) => ({world,pixel:pixels[i]}));
            const pose = fitSpatialCamera({base, points:[...floor,...samples.slice(0,2)],
                validation:samples[2], refineFocal:horizontalFov === null});
            const outcome = await saveStationCamera(feed,pose,capture,cameraId);
            if (original !== identity) return;
            const px = v => v.toFixed(1) + ' px';
            message = outcome.message + ' Kontrola nad rohem 2 při kalibraci z podlahy ' + px(pose.spatial.baseValidationPx)
                + ', po úpravě ' + px(pose.spatial.validationPx) + '. Chyba podlahy ' + px(pose.rmsPx) + '.';
        } catch (error) {
            message = 'Kamera zůstala v původním nastavení. ' + error.message;
        } finally {saving = false; refresh();}
    };
    if (location.hash === '#spatial') panel.open = true;
    panel.ontoggle = refresh;
    return {refresh};
}
