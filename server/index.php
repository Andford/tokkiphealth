<?php
// The panel: your clients and their PCs at a glance (green, yellow, red, grey),
// each PC's last report and history, the technician's reports, and the
// settings for the alert e-mails. The first visit sets the password.

declare(strict_types=1);
require __DIR__ . '/lib.php';

session_set_cookie_params(['lifetime' => 0, 'path' => '/', 'secure' => ($_SERVER['HTTPS'] ?? '') !== '' && $_SERVER['HTTPS'] !== 'off', 'httponly' => true, 'samesite' => 'Strict']);
session_name('tkh');
session_start();
header('Cache-Control: no-store');
header("Content-Security-Policy: default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'none'");

function csrf(): string {
    return $_SESSION['csrf'] ??= bin2hex(random_bytes(16));
}
function csrf_field(): string {
    return '<input type="hidden" name="csrf" value="' . csrf() . '">';
}
function posted(): bool {
    if ($_SERVER['REQUEST_METHOD'] !== 'POST') return false;
    if (!hash_equals(csrf(), (string)($_POST['csrf'] ?? ''))) {
        http_response_code(400);
        exit('Formulario vencido: recarga la página.');
    }
    return true;
}
function go(string $to): never {
    header('Location: ' . $to);
    exit;
}
function ago(?int $t): string {
    if (!$t) return 'nunca';
    $s = time() - $t;
    if ($s < 90) return 'hace un momento';
    if ($s < 3600) return 'hace ' . intdiv($s, 60) . ' min';
    if ($s < 86400) return 'hace ' . intdiv($s, 3600) . ' h';
    return 'hace ' . intdiv($s, 86400) . ' d';
}
function gb(float $b): string {
    return number_format($b / 1073741824, $b >= 100 * 1073741824 ? 0 : 1) . ' GB';
}
const COLOURS = ['green' => 'Bien', 'yellow' => 'Revisar', 'red' => 'Atender', 'grey' => 'Sin reportar', 'new' => 'Nueva'];

// ── Setting the password, signing in and out ──

$hash = setting('admin_hash');
$msg = '';
if (!$hash) {
    // Whoever opens the panel first must prove they can see the hosting's files:
    // the key is written to data/clave-inicial.txt, readable only from Hostinger.
    $keyFile = DATA_DIR . '/clave-inicial.txt';
    db();
    if (!is_file($keyFile)) file_put_contents($keyFile, new_code() . new_code() . "\n");
    $key = trim((string)file_get_contents($keyFile));
    if (posted()) {
        $p = (string)($_POST['p'] ?? '');
        if (!hash_equals($key, strtoupper(trim((string)($_POST['k'] ?? ''))))) {
            sleep(2);
            $msg = 'La clave inicial no es esa.';
        } elseif (strlen($p) < 12) $msg = 'Usa al menos 12 caracteres.';
        elseif ($p !== ($_POST['p2'] ?? '')) $msg = 'No coinciden.';
        else {
            set_setting('admin_hash', password_hash($p, PASSWORD_DEFAULT));
            set_setting('host', $_SERVER['HTTP_HOST'] ?? 'tkhlty.loperstack.com');
            @unlink($keyFile);
            session_regenerate_id(true);
            $_SESSION['in'] = true;
            go('/?s=1');
        }
    }
    page('Primera vez', '<form method="post" class="card narrow"><h1>Bienvenido</h1><p>Elige la contraseña del panel. Primero, la clave inicial: está en <code>tkhlty.loperstack.com/public_html/data/clave-inicial.txt</code> (hPanel → Archivos → Administrador de archivos).</p>'
        . ($msg ? '<p class="bad">' . h($msg) . '</p>' : '') . csrf_field()
        . '<label>Clave inicial<input name="k" autocomplete="off" required></label>'
        . '<label>Contraseña nueva del panel<input type="password" name="p" autocomplete="new-password" required minlength="12"></label>'
        . '<label>Otra vez<input type="password" name="p2" autocomplete="new-password" required></label><button>Guardar</button></form>', false);
}
if (isset($_GET['out'])) {
    $_SESSION = [];
    session_destroy();
    go('/');
}
if (empty($_SESSION['in'])) {
    if (posted()) {
        if (password_verify((string)($_POST['p'] ?? ''), $hash)) {
            session_regenerate_id(true);
            $_SESSION['in'] = true;
            go('/');
        }
        sleep(2);
        $msg = 'Contraseña incorrecta.';
    }
    page('Entrar', '<form method="post" class="card narrow"><h1>Tokkip Healthy PC</h1>' . ($msg ? '<p class="bad">' . h($msg) . '</p>' : '') . csrf_field()
        . '<label>Contraseña<input type="password" name="p" autocomplete="current-password" required autofocus></label><button>Entrar</button></form>', false);
}

// ── Actions ──

if (posted()) {
    $do = $_POST['do'] ?? '';
    $pdo = db();
    switch ($do) {
        case 'client_add':
            $name = trim((string)($_POST['name'] ?? ''));
            if ($name !== '') $pdo->prepare('INSERT INTO clients (name, code, created) VALUES (?, ?, ?)')->execute([mb_substr($name, 0, 80), new_code(), time()]);
            go('/');
        case 'client_code':
            $pdo->prepare('UPDATE clients SET code = ? WHERE id = ?')->execute([new_code(), (int)$_POST['id']]);
            go('/');
        case 'client_del':
            $pdo->prepare('DELETE FROM clients WHERE id = ?')->execute([(int)$_POST['id']]);
            go('/');
        case 'pc_pause':
            $pdo->prepare('UPDATE devices SET paused = 1 - paused WHERE id = ?')->execute([(int)$_POST['id']]);
            go('/?pc=' . (int)$_POST['id']);
        case 'pc_del':
            $pdo->prepare('DELETE FROM devices WHERE id = ?')->execute([(int)$_POST['id']]);
            go('/');
        case 'settings':
            set_setting('alert_to', trim((string)($_POST['alert_to'] ?? '')));
            set_setting('smtp_user', trim((string)($_POST['smtp_user'] ?? '')));
            if (($_POST['smtp_pass'] ?? '') !== '') set_setting('smtp_pass', (string)$_POST['smtp_pass']);
            go('/?s=1&saved=1');
        case 'test_mail':
            $ok = mail_alert('Prueba de Tokkip Healthy PC', "Si lees esto, las alertas te van a llegar aquí.\n\n" . base_url());
            go('/?s=1&mail=' . ($ok ? 'ok' : 'fail'));
        case 'password':
            $p = (string)($_POST['p'] ?? '');
            if (strlen($p) >= 12 && $p === ($_POST['p2'] ?? '')) {
                set_setting('admin_hash', password_hash($p, PASSWORD_DEFAULT));
                go('/?s=1&pw=ok');
            }
            go('/?s=1&pw=bad');
    }
    go('/');
}

// ── Pages ──

if (isset($_GET['doc'])) {
    $s = db()->prepare('SELECT html FROM docs WHERE id = ?');
    $s->execute([(int)$_GET['doc']]);
    $html = $s->fetchColumn();
    if ($html === false) go('/');
    // The report as the app wrote it, in a sandbox: no scripts, nothing else of the panel.
    header("Content-Security-Policy: sandbox; default-src 'none'; style-src 'unsafe-inline'; img-src data:");
    echo $html;
    exit;
}

if (isset($_GET['s'])) {
    $notes = [
        'saved' => ['ok', 'Guardado.'],
        'mail' => ($_GET['mail'] ?? '') === 'ok' ? ['ok', 'Correo de prueba enviado: revisa tu bandeja.'] : ['bad', 'No se pudo enviar: revisa el buzón y su contraseña.'],
        'pw' => ($_GET['pw'] ?? '') === 'ok' ? ['ok', 'Contraseña cambiada.'] : ['bad', 'La contraseña nueva necesita 12 caracteres y coincidir.'],
    ];
    $note = '';
    foreach ($notes as $k => [$c, $t]) if (isset($_GET[$k])) $note .= "<p class=\"$c\">" . h($t) . '</p>';
    $cron = (int)setting('cron_last', '0');
    page('Ajustes', '<p><a href="/">← Todas las PCs</a></p><h1>Ajustes</h1>' . $note
        . '<form method="post" class="card"><h2>Alertas por correo</h2>' . csrf_field() . '<input type="hidden" name="do" value="settings">'
        . '<label>Mandar las alertas a<input type="email" name="alert_to" value="' . h(setting('alert_to')) . '" placeholder="tu@correo.com" multiple></label>'
        . '<label>Desde el buzón<input type="email" name="smtp_user" value="' . h(setting('smtp_user') ?: 'alertas@loperstack.com') . '"></label>'
        . '<label>Contraseña del buzón<input type="password" name="smtp_pass" autocomplete="new-password" placeholder="' . (setting('smtp_pass') ? '•••••••• (guardada; escribe para cambiarla)' : 'la del buzón de Hostinger') . '"></label>'
        . '<button>Guardar</button></form>'
        . '<form method="post" class="card row">' . csrf_field() . '<input type="hidden" name="do" value="test_mail"><p>Manda un correo de prueba con lo guardado.</p><button class="ghost">Probar correo</button></form>'
        . '<form method="post" class="card"><h2>Contraseña del panel</h2>' . csrf_field() . '<input type="hidden" name="do" value="password">'
        . '<label>Nueva<input type="password" name="p" autocomplete="new-password" minlength="12"></label><label>Otra vez<input type="password" name="p2" autocomplete="new-password"></label><button class="ghost">Cambiar</button></form>'
        . '<p class="muted">Revisión automática (cron): ' . ($cron ? ago($cron) : 'todavía no corre') . '.</p>');
}

if (isset($_GET['pc'])) {
    $s = db()->prepare('SELECT d.*, c.name AS client FROM devices d JOIN clients c ON c.id = d.client_id WHERE d.id = ?');
    $s->execute([(int)$_GET['pc']]);
    $d = $s->fetch();
    if (!$d) go('/');
    $r = json_decode((string)$d['last'], true) ?: [];
    $al = db()->prepare('SELECT * FROM alerts WHERE device_id = ? ORDER BY closed IS NOT NULL, opened DESC LIMIT 20');
    $al->execute([$d['id']]);
    $hist = db()->prepare('SELECT at, score FROM reports WHERE device_id = ? AND at > ? ORDER BY at');
    $hist->execute([$d['id'], time() - 30 * 86400]);
    $docs = db()->prepare('SELECT id, at, title FROM docs WHERE device_id = ? ORDER BY at DESC');
    $docs->execute([$d['id']]);
    $h = $r['health'] ?? [];
    $w = $r['windows'] ?? [];
    $ws = $w['support'] ?? win_support($w) ?? [];
    $until = !empty($ws['until']) ? date('d/m/Y', strtotime($ws['until'])) : '';
    $sup = ['ok' => 'Con soporte' . ($until ? " hasta $until" : ''), 'soon' => "Se le acaba el $until", 'esu' => "Solo con ESU (hasta $until)", 'ended' => 'Sin soporte'][$ws['state'] ?? ''] ?? '—';
    $temps = '';
    foreach (($r['temps'] ?? []) as $t) {
        $lvl = heat($t);
        $temps .= '<li class="' . $lvl . '"><span>' . h(ucfirst(PART[$t['kind']] ?? 'Pieza')) . '</span><b>' . (int)round((float)$t['celsius']) . ' °C</b></li>';
    }
    $alerts = '';
    foreach ($al->fetchAll() as $a) {
        $alerts .= '<li class="' . ($a['closed'] ? 'closed' : 'open') . '">' . h($a['text']) . '<small>' . ($a['closed'] ? 'resuelta ' . ago((int)$a['closed']) : 'desde ' . ago((int)$a['opened'])) . '</small></li>';
    }
    $docList = '';
    foreach ($docs->fetchAll() as $x) $docList .= '<li><a href="/?doc=' . $x['id'] . '" target="_blank" rel="noopener">' . h($x['title']) . '</a><small>' . date('d/m/Y', (int)$x['at']) . '</small></li>';
    $free = (float)($h['diskFree'] ?? 0);
    $total = (float)($h['diskTotal'] ?? 0);
    page(h($d['name']), '<p><a href="/">← Todas las PCs</a></p>'
        . '<header class="pc-head"><span class="dot ' . h($d['status']) . '"></span><div><h1>' . h($d['name']) . '</h1><p class="muted">' . h($d['client']) . ' · último reporte ' . ago($d['last_seen'] ? (int)$d['last_seen'] : null) . ($d['paused'] ? ' · <b>alertas en pausa</b>' : '') . '</p></div><b class="score">' . (int)($h['score'] ?? 0) . '</b></header>'
        . '<section class="grid">'
        . '<div class="card"><h2>Equipo</h2><dl><dt>Windows</dt><dd>' . h(($w['name'] ?? '') ?: (($r['pc']['os'] ?? '') ?: '—')) . '<br><small>' . h(($w['version'] ?? '') . ' · ' . $sup) . '</small></dd><dt>Procesador</dt><dd>' . h($r['pc']['cpu'] ?? '—') . '</dd><dt>Memoria</dt><dd>' . (isset($r['pc']['ram']) ? gb((float)$r['pc']['ram']) : '—') . '</dd><dt>Healthy PC</dt><dd>' . h($r['app'] ?? '—') . '</dd></dl></div>'
        . '<div class="card"><h2>Ahora</h2><dl><dt>Espacio libre</dt><dd>' . ($total ? gb($free) . ' de ' . gb($total) : '—') . '</dd><dt>Antivirus</dt><dd>' . (($r['defender']['realtime'] ?? null) === false ? '<b class="bad">Apagado</b>' : (isset($r['defender']) ? 'Encendido' : '—')) . '</dd><dt>Actualizaciones de Windows</dt><dd>' . (isset($r['updates']['windows']) ? (int)$r['updates']['windows'] . ' pendientes' : '—') . '</dd><dt>Última limpieza</dt><dd>' . (!empty($r['lastClean']) ? ago(intdiv((int)$r['lastClean'], 1000)) : 'nunca') . '</dd></dl></div>'
        . '<div class="card"><h2>Temperaturas</h2>' . ($temps ? '<ul class="temps">' . $temps . '</ul>' : '<p class="muted">Esta PC no da temperaturas.</p>') . '</div>'
        . '</section>'
        . '<section class="card"><h2>Salud, últimos 30 días</h2>' . spark($hist->fetchAll()) . '</section>'
        . '<section class="card"><h2>Alertas</h2>' . ($alerts ? '<ul class="alerts">' . $alerts . '</ul>' : '<p class="muted">Ninguna.</p>') . '</section>'
        . '<section class="card"><h2>Reportes de mantenimiento</h2>' . ($docList ? '<ul class="docs">' . $docList . '</ul>' : '<p class="muted">Todavía no hay.</p>') . '</section>'
        . '<section class="row-actions"><form method="post">' . csrf_field() . '<input type="hidden" name="do" value="pc_pause"><input type="hidden" name="id" value="' . $d['id'] . '"><button class="ghost">' . ($d['paused'] ? 'Reanudar alertas' : 'Pausar alertas') . '</button></form>'
        . '<form method="post">' . csrf_field() . '<input type="hidden" name="do" value="pc_del"><input type="hidden" name="id" value="' . $d['id'] . '"><button class="danger">Quitar PC</button></form></section>');
}

/** The health of the last 30 days as a small line. */
function spark(array $rows): string {
    if (count($rows) < 2) return '<p class="muted">Hace falta más de un reporte.</p>';
    $t0 = (int)$rows[0]['at'];
    $t1 = max($t0 + 1, (int)end($rows)['at']);
    $pts = [];
    foreach ($rows as $r) $pts[] = round(((int)$r['at'] - $t0) / ($t1 - $t0) * 600, 1) . ',' . round(100 - (int)$r['score'], 1);
    return '<svg class="spark" viewBox="0 -4 600 108" preserveAspectRatio="none"><line x1="0" x2="600" y1="25" y2="25"/><polyline points="' . implode(' ', $pts) . '"/></svg>';
}

// Home: every client and its PCs.
$clients = db()->query('SELECT * FROM clients ORDER BY name')->fetchAll();
$devices = db()->query('SELECT * FROM devices ORDER BY name')->fetchAll();
$openA = [];
foreach (db()->query('SELECT device_id, COUNT(*) n FROM alerts WHERE closed IS NULL GROUP BY device_id')->fetchAll() as $x) $openA[(int)$x['device_id']] = (int)$x['n'];
$count = array_count_values(array_column($devices, 'status'));
$body = '<header class="top"><h1>Tus PCs</h1><nav><a href="/?s=1">Ajustes</a> · <a href="/?out=1">Salir</a></nav></header>';
$body .= '<section class="summary">';
foreach (['red', 'yellow', 'green', 'grey'] as $c) $body .= '<div class="card sum ' . $c . '"><b>' . ($count[$c] ?? 0) . '</b><span>' . COLOURS[$c] . '</span></div>';
$body .= '</section>';
if (!setting('alert_to') || !setting('smtp_pass')) $body .= '<p class="card warn">Las alertas por correo todavía no están configuradas: <a href="/?s=1">ve a Ajustes</a>.</p>';
foreach ($clients as $c) {
    $mine = array_filter($devices, fn($d) => (int)$d['client_id'] === (int)$c['id']);
    $body .= '<section class="card client"><header><h2>' . h($c['name']) . '</h2><span class="code" title="Código para inscribir sus PCs">' . h($c['code']) . '</span>'
        . '<form method="post">' . csrf_field() . '<input type="hidden" name="do" value="client_code"><input type="hidden" name="id" value="' . $c['id'] . '"><button class="ghost small" title="Si el código se compartió de más">Nuevo código</button></form>'
        . (!$mine ? '<form method="post">' . csrf_field() . '<input type="hidden" name="do" value="client_del"><input type="hidden" name="id" value="' . $c['id'] . '"><button class="ghost small">Borrar</button></form>' : '')
        . '</header>';
    if (!$mine) $body .= '<p class="muted">Sin PCs todavía. En la PC: Healthy PC → modo técnico → Inscribir en monitoreo, con el código ' . h($c['code']) . '.</p>';
    else {
        $body .= '<ul class="pcs">';
        foreach ($mine as $d) {
            $r = json_decode((string)$d['last'], true) ?: [];
            $n = $openA[(int)$d['id']] ?? 0;
            $body .= '<li><a href="/?pc=' . $d['id'] . '"><span class="dot ' . h($d['status']) . '"></span><b>' . h($d['name']) . '</b><span class="muted">' . (int)($r['health']['score'] ?? 0) . '/100 · ' . ago($d['last_seen'] ? (int)$d['last_seen'] : null) . '</span>'
                . ($n ? '<span class="badge">' . $n . ' alerta' . ($n > 1 ? 's' : '') . '</span>' : '') . '</a></li>';
        }
        $body .= '</ul>';
    }
    $body .= '</section>';
}
$body .= '<form method="post" class="card row">' . csrf_field() . '<input type="hidden" name="do" value="client_add"><input name="name" placeholder="Nombre del cliente nuevo" required maxlength="80"><button>Agregar cliente</button></form>';
page('Tus PCs', $body);

function page(string $title, string $body, bool $in = true): never {
    echo '<!doctype html><html lang="es"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><meta name="robots" content="noindex,nofollow"><title>' . $title . ' · Tokkip Healthy PC</title><style>'
        . ':root{--bg:#fbf5f7;--card:#fff;--ink:#24161d;--soft:#7a5a68;--line:#f0dde4;--accent:#8a2f52;--green:#1f9d5c;--yellow:#e0a100;--red:#d23c3c;--grey:#9a8f94;color-scheme:light}'
        . '@media(prefers-color-scheme:dark){:root{--bg:#160f13;--card:#21181d;--ink:#f6e9ef;--soft:#b9a2ad;--line:#3a2a32;--accent:#f0a3c0;color-scheme:dark}}'
        . '*{box-sizing:border-box}body{margin:0;background:var(--bg);color:var(--ink);font:15px/1.5 "Segoe UI",system-ui,sans-serif}main{max-width:980px;margin:0 auto;padding:28px 18px 60px}'
        . 'h1{font-size:26px;margin:0 0 4px}h2{font-size:16px;margin:0 0 10px}a{color:var(--accent)}.muted{color:var(--soft)}small{color:var(--soft);display:block}'
        . '.card{background:var(--card);border:1px solid var(--line);border-radius:20px;padding:18px 20px;margin:0 0 14px}.narrow{max-width:420px;margin:12vh auto}'
        . 'label{display:block;margin:10px 0;font-weight:600;font-size:13px;color:var(--soft)}input{display:block;width:100%;margin-top:4px;font:inherit;padding:11px 14px;border-radius:12px;border:2px solid var(--line);background:var(--bg);color:var(--ink)}'
        . 'button{font:600 14px "Segoe UI",system-ui;padding:11px 20px;border-radius:99px;border:0;background:var(--accent);color:#fff;cursor:pointer}button.ghost{background:transparent;color:var(--accent);border:2px solid var(--line)}button.small{padding:5px 12px;font-size:12px}button.danger{background:var(--red)}'
        . '.top{display:flex;justify-content:space-between;align-items:baseline;margin-bottom:16px}.summary{display:grid;grid-template-columns:repeat(4,1fr);gap:12px;margin-bottom:6px}.sum b{font-size:30px;display:block}.sum{border-top:5px solid var(--grey)}.sum.red{border-top-color:var(--red)}.sum.yellow{border-top-color:var(--yellow)}.sum.green{border-top-color:var(--green)}'
        . '.client header{display:flex;align-items:center;gap:10px;margin-bottom:6px}.client header h2{margin:0;flex:1}.code{font:600 13px ui-monospace,monospace;background:var(--bg);padding:4px 10px;border-radius:8px;letter-spacing:.05em}'
        . '.pcs{list-style:none;margin:0;padding:0}.pcs a{display:flex;align-items:center;gap:12px;padding:10px 8px;border-radius:12px;text-decoration:none;color:inherit}.pcs a:hover{background:var(--bg)}.pcs b{flex:0 0 auto}.pcs .muted{flex:1}'
        . '.dot{width:14px;height:14px;border-radius:50%;background:var(--grey);flex:none}.dot.green{background:var(--green)}.dot.yellow{background:var(--yellow)}.dot.red{background:var(--red);box-shadow:0 0 0 4px color-mix(in srgb,var(--red) 25%,transparent)}'
        . '.badge{background:var(--red);color:#fff;border-radius:99px;padding:2px 10px;font-size:12px;font-weight:600}.row{display:flex;gap:12px;align-items:center}.row input{margin:0}.row p{margin:0;flex:1}'
        . '.pc-head{display:flex;gap:14px;align-items:center;margin-bottom:14px}.pc-head div{flex:1}.pc-head .dot{width:22px;height:22px}.score{font-size:40px}'
        . '.grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(260px,1fr));gap:14px;margin-bottom:14px}.grid .card{margin:0}dl{margin:0;display:grid;grid-template-columns:auto 1fr;gap:6px 14px}dt{color:var(--soft)}dd{margin:0}'
        . '.temps,.alerts,.docs{list-style:none;margin:0;padding:0;display:grid;gap:6px}.temps li{display:flex;justify-content:space-between}.temps .warm b{color:var(--yellow)}.temps .hot b{color:var(--red)}'
        . '.alerts li{padding:10px 14px;border-radius:12px;background:color-mix(in srgb,var(--red) 10%,transparent)}.alerts li.closed{background:var(--bg);color:var(--soft)}.docs li{display:flex;justify-content:space-between}'
        . '.spark{width:100%;height:110px}.spark polyline{fill:none;stroke:var(--accent);stroke-width:2.5;vector-effect:non-scaling-stroke}.spark line{stroke:var(--line);stroke-dasharray:4 4;vector-effect:non-scaling-stroke}'
        . '.row-actions{display:flex;gap:10px;justify-content:flex-end}.ok{color:var(--green);font-weight:600}.bad{color:var(--red);font-weight:600}.warn{border-color:var(--yellow)}'
        . '@media(max-width:640px){.summary{grid-template-columns:repeat(2,1fr)}}'
        . '</style></head><body><main>' . $body . '</main></body></html>';
    exit;
}
