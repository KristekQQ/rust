import {fitCameraCapture} from './calibration-fit.mjs';
import {fitSpatialCamera} from './calibration-spatial.mjs';
import {controllerTargetCount} from './calibration-controller-run.mjs';
import {localCalibrationFov, saveStationCamera} from './station-profile.mjs';

export function setupControllerCalibration(feed, getContext) {
    const panel = document.querySelector('#controller');
    if (!feed.stillUrl) {panel.hidden = true; return () => {};}
    const get = name => panel.querySelector('[data-controller="' + name + '"]');
    const status = get('status'), photo = get('photo'), back = get('back'), save = get('save');
    const key = feed.draftKey + '.controller';
    let runKey = null, clicks = [], currentPhoto = null, request = null;
    let message = '', retryAfter = 0, finished = false, saving = false;
    function hidePhoto() {
        if (currentPhoto) URL.revokeObjectURL(currentPhoto.url);
        currentPhoto = null;
        photo.hidden = true;
        photo.removeAttribute('src');
    }
    function persist() {
        try {localStorage.setItem(key, JSON.stringify({runKey,clicks,finished}));} catch {}
    }
    async function loadPhoto(run,session,index,cameraId,size,identity) {
        const ticket = {};
        request = ticket;
        try {
            const query = new URLSearchParams({run,session});
            const res = await fetch('/api/controller-frames/' + index + '?' + query,
                {cache:'no-store',signal:AbortSignal.timeout(6000)});
            if (!res.ok) {
                if (res.status === 425) throw Error('Čekám na spárovanou fotku.');
                if (res.status === 422 || res.status === 410) {
                    const expired = Error('K této sérii chybí snímek z kamery. Podrž B v zarovnané aréně a zopakuj jen terče.');
                    expired.expired = true;
                    throw expired;
                }
                if (res.status === 503) throw Error('Čekám na synchronizaci hodin Questu a kamery.');
                throw Error('Fotka pro tento bod není dostupná. Pokud se neobjeví, spusť v brýlích nové měření.');
            }
            if (res.headers.get('X-Camera-Id') !== cameraId) throw Error('Snímek pochází z jiného objektivu.');
            const url = URL.createObjectURL(await res.blob());
            let retained = false;
            try {
                const image = new Image(); image.src = url;
                await image.decode();
                if (runKey !== identity || ticket !== request || clicks.length !== index) return;
                if (image.naturalWidth !== size[0] || image.naturalHeight !== size[1]) throw Error('Rozměry snímku se změnily.');
                currentPhoto = {url,index}; retained = true;
                photo.src = url; photo.hidden = false; message = '';
            } finally { if (!retained) URL.revokeObjectURL(url); }
        } catch (e) {
            if (runKey === identity && ticket === request) {
                message = e.message; retryAfter = e.expired ? Infinity : Date.now() + 1800;
            }
        } finally {
            if (ticket === request) {request = null; refresh();}
        }
    }
    function refresh() {
        const {capture,pixels,size,cameraId} = getContext();
        const total = controllerTargetCount(capture);
        const measured = total === null ? 0 : capture.controllerSamples.length;
        const complete = total !== null && measured === total;
        // Completed samples are expressed in the saved floor frame. A later tracking
        // reset requires alignment for gameplay but does not move the measurements.
        const ready = total !== null && capture.state === 'complete' && (capture.alignmentRequired === false || complete)
            && capture.points.length === 4 && size && cameraId && pixels.length >= 4;
        const id = ready ? JSON.stringify([capture.session,capture.controllerRun,
            pixels.slice(0,4),size,cameraId]) : null;
        if (id !== runKey) {
            hidePhoto(); request = null; clicks = []; message = ''; finished = false; retryAfter = 0; runKey = id;
            try {
                const prior = JSON.parse(localStorage.getItem(key));
                if (id && prior?.runKey === id && Array.isArray(prior.clicks) && prior.clicks.length <= total) {
                    clicks = prior.clicks; finished = !!prior.finished;
                }
            } catch {}
        }
        let hint;
        if (!size || pixels.length < 4) hint = 'Nejprve označ čtyři rohy ve snímku mobilu.';
        else if (capture?.alignmentRequired && !complete) hint = 'Nejprve v Questu zarovnej podlahu podle uložených rohů.';
        else if (!id) hint = 'Podrž pravé B v zarovnané aréně. Objeví se první prostorový terč.';
        else if (!complete) hint = `V brýlích potvrzeno ${measured}/${total} terčů.`;
        else if (clicks.length === total) hint = finished ? 'Měření uloženo.' : `Označeno ${total}/${total} snímků. Můžeš ověřit výsledek.`;
        else if (clicks.length === total - 1) hint = `Na kontrolní fotce ${total}/${total} klikni na střed rukojeti pravého ovladače.`;
        else hint = `Na fotce ${clicks.length + 1}/${total} klikni na střed rukojeti pravého ovladače v dlani.`;
        const text = message && retryAfter === Infinity ? message : message ? hint + ' ' + message : hint;
        if (status.textContent !== text) status.textContent = text;
        back.disabled = saving || !id || clicks.length === 0;
        save.disabled = saving || !id || !complete || clicks.length !== total;
        save.textContent = total === null ? 'Ověřit a uložit' : `Ověřit terč ${total}/${total} a uložit`;
        if (panel.open && id && complete && clicks.length < total && !currentPhoto && !request && Date.now() >= retryAfter)
            void loadPhoto(capture.controllerRun,capture.session,clicks.length,cameraId,size,id);
    }
    photo.onclick = event => {
        if (!currentPhoto || !photo.naturalWidth || currentPhoto.index !== clicks.length) return;
        const rect = photo.getBoundingClientRect();
        clicks.push([(event.clientX - rect.left)*photo.naturalWidth/rect.width,(event.clientY - rect.top)*photo.naturalHeight/rect.height]);
        hidePhoto(); message = ''; persist(); refresh();
    };
    back.onclick = () => {
        request = null; hidePhoto(); clicks.pop(); message = ''; finished = false; retryAfter = 0; persist(); refresh();
    };
    save.onclick = async () => {
        if (saving || save.disabled) return;
        const original = runKey;
        const {capture,pixels,size,cameraId,horizontalFov} = getContext();
        saving = true;
        refresh();
        try {
            const [width,height] = size;
            const seed = localCalibrationFov(feed,{capture,cameraId,size});
            const base = fitCameraCapture({capture,pixels:pixels.slice(0,4),width,height,horizontalFov:horizontalFov ?? seed});
            const elevated = capture.controllerSamples.map((s,i)=>({world:s.world,pixel:clicks[i]}));
            const floor = capture.points.map((world,i)=>({world,pixel:pixels[i]}));
            const pose = fitSpatialCamera({base,points:floor.concat(elevated.slice(0,-1)),
                validation:elevated.at(-1),refineFocal:horizontalFov === null});
            if (pose.spatial.validationPx > pose.spatial.baseValidationPx + 0.01) {
                throw Error('Kontrolní terč se nezlepšil. Ponechávám původní kalibraci.');
            }
            const outcome = await saveStationCamera(feed,pose,capture,cameraId);
            if (original !== runKey) return;
            finished = outcome.saved;
            persist();
            message = outcome.message + ` Kontrolní terč ${elevated.length}/${elevated.length} při výpočtu z podlahy ` + pose.spatial.baseValidationPx.toFixed(1)
                + ' px, po zpřesnění ' + pose.spatial.validationPx.toFixed(1) + ' px.';
        } catch (e) {message = e.message;}
        finally {saving = false; refresh();}
    };
    if (location.hash === '#controller') panel.open = true;
    panel.ontoggle = refresh;
    return refresh;
}
