<?php
// Tokkip Healthy PC · monitoreo (tkhlty.loperstack.com): what the panel, the
// API and the cron share. SQLite in data/ (which the web never serves), no
// secrets in the code: the panel's password and the mailbox's are set from the
// panel itself and kept in the database.

declare(strict_types=1);

const DATA_DIR = __DIR__ . '/data';
const SILENT_HOURS = 48;
const KEEP_DAYS = 90;

function db(): PDO {
    static $pdo = null;
    if ($pdo) return $pdo;
    if (!is_dir(DATA_DIR)) mkdir(DATA_DIR, 0700, true);
    $pdo = new PDO('sqlite:' . DATA_DIR . '/tk.sqlite', null, null, [
        PDO::ATTR_ERRMODE => PDO::ERRMODE_EXCEPTION,
        PDO::ATTR_DEFAULT_FETCH_MODE => PDO::FETCH_ASSOC,
    ]);
    $pdo->exec('PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;');
    $pdo->exec(<<<SQL
CREATE TABLE IF NOT EXISTS settings (k TEXT PRIMARY KEY, v TEXT);
CREATE TABLE IF NOT EXISTS clients (
  id INTEGER PRIMARY KEY, name TEXT NOT NULL, code TEXT NOT NULL UNIQUE, created INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS devices (
  id INTEGER PRIMARY KEY, client_id INTEGER NOT NULL REFERENCES clients(id) ON DELETE CASCADE,
  name TEXT NOT NULL, token TEXT NOT NULL UNIQUE, created INTEGER NOT NULL,
  last_seen INTEGER, last TEXT, status TEXT DEFAULT 'new', paused INTEGER DEFAULT 0
);
CREATE TABLE IF NOT EXISTS reports (
  id INTEGER PRIMARY KEY, device_id INTEGER NOT NULL REFERENCES devices(id) ON DELETE CASCADE,
  at INTEGER NOT NULL, score INTEGER, body TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS reports_device ON reports(device_id, at);
CREATE TABLE IF NOT EXISTS alerts (
  id INTEGER PRIMARY KEY, device_id INTEGER NOT NULL REFERENCES devices(id) ON DELETE CASCADE,
  kind TEXT NOT NULL, text TEXT NOT NULL, opened INTEGER NOT NULL, closed INTEGER
);
CREATE INDEX IF NOT EXISTS alerts_open ON alerts(device_id, kind, closed);
CREATE TABLE IF NOT EXISTS docs (
  id INTEGER PRIMARY KEY, device_id INTEGER NOT NULL REFERENCES devices(id) ON DELETE CASCADE,
  at INTEGER NOT NULL, title TEXT NOT NULL, html TEXT NOT NULL
);
SQL);
    return $pdo;
}

function setting(string $k, ?string $default = null): ?string {
    $s = db()->prepare('SELECT v FROM settings WHERE k = ?');
    $s->execute([$k]);
    $v = $s->fetchColumn();
    return $v === false ? $default : $v;
}

function set_setting(string $k, ?string $v): void {
    db()->prepare('INSERT INTO settings (k, v) VALUES (?, ?) ON CONFLICT(k) DO UPDATE SET v = excluded.v')->execute([$k, $v]);
}

function h(?string $s): string {
    return htmlspecialchars((string)$s, ENT_QUOTES, 'UTF-8');
}

function token_hash(string $t): string {
    return hash('sha256', $t);
}

/** A code a person can type: 8 letters and digits, without the ones that look alike. */
function new_code(): string {
    $abc = 'ABCDEFGHJKMNPQRSTUVWXYZ23456789';
    $c = '';
    for ($i = 0; $i < 8; $i++) $c .= $abc[random_int(0, strlen($abc) - 1)];
    return substr($c, 0, 4) . '-' . substr($c, 4);
}

// ── What a report means ──

/** The same thresholds as the app (src/core/temps.ts). */
function heat(array $t): string {
    $c = (float)($t['celsius'] ?? 0);
    $max = isset($t['max']) ? (float)$t['max'] : null;
    switch ($t['kind'] ?? '') {
        case 'cpu': return $c >= 85 ? 'hot' : ($c >= 72 ? 'warm' : 'ok');
        case 'gpu': return $c >= 87 ? 'hot' : ($c >= 77 ? 'warm' : 'ok');
        case 'disk':
            if ($max) return $c >= $max - 5 ? 'hot' : ($c >= $max - 15 ? 'warm' : 'ok');
            return $c >= 65 ? 'hot' : ($c >= 55 ? 'warm' : 'ok');
    }
    return 'ok';
}

// ── Windows' support: the same table as the app (src/core/winver.ts) ──
// Kept here too so new dates reach every PC without updating the app.

const WIN_HOME = ['21H2' => '2023-10-10', '22H2' => '2024-10-08', '23H2' => '2025-11-11', '24H2' => '2026-10-13', '25H2' => '2027-10-12', '26H2' => '2029-10-09'];
const WIN_BUSINESS = ['21H2' => '2024-10-08', '22H2' => '2025-10-14', '23H2' => '2026-11-10', '24H2' => '2027-10-12', '25H2' => '2028-10-10'];
const WIN10_END = '2025-10-14';
const ESU_END = '2027-10-12';

/** ['state' => ok|soon|esu|ended, 'until' => yyyy-mm-dd|null] or null when unknown. */
function win_support(array $w, ?int $now = null): ?array {
    $now ??= time();
    $build = (int)($w['build'] ?? 0);
    if (!$build) return null;
    $edition = (string)($w['edition'] ?? '');
    $at = fn(string $d) => strtotime($d . ' 12:00:00');
    if (preg_match('/Enterprise/i', $edition) && preg_match('/S$|LTSC/i', $edition)) return ['state' => 'ok', 'until' => null];
    if ((int)($w['windows'] ?? 0) === 10) {
        if ($now < $at(WIN10_END)) return ['state' => 'ok', 'until' => WIN10_END];
        return $now < $at(ESU_END) ? ['state' => 'esu', 'until' => ESU_END] : ['state' => 'ended', 'until' => ESU_END];
    }
    if ($build >= 28000 && $build < 29000) return ['state' => 'ok', 'until' => null];
    $business = preg_match('/^(Enterprise|Education|IoTEnterprise|ServerRdsh)/i', $edition) && !preg_match('/S$/', $edition);
    $version = strtoupper((string)($w['version'] ?? ''));
    $end = ($business ? WIN_BUSINESS : WIN_HOME)[$version] ?? null;
    if (!$end) return preg_match('/^2[01]H[12]$|^1\d{3}$/', $version) ? ['state' => 'ended', 'until' => null] : ['state' => 'ok', 'until' => null];
    if ($now >= $at($end)) return ['state' => 'ended', 'until' => $end];
    if ($at($end) - $now < 90 * 86400) return ['state' => 'soon', 'until' => $end];
    return ['state' => 'ok', 'until' => $end];
}

const PART = ['cpu' => 'el procesador', 'gpu' => 'la tarjeta de video', 'disk' => 'el disco'];

/**
 * What's wrong in a report: [kind => text] for the alerts, and a colour.
 * red: something to act on now; yellow: worth a look; green: fine.
 */
function judge(array $r): array {
    $alerts = [];
    $yellow = [];
    $d = $r['defender'] ?? null;
    if (is_array($d) && array_key_exists('realtime', $d) && $d['realtime'] === false) $alerts['antivirus'] = 'El antivirus (protección en tiempo real) está apagado.';
    if (is_array($d) && (int)($d['threats'] ?? 0) > 0) $alerts['threats'] = 'Windows Defender encontró ' . (int)$d['threats'] . ' amenaza(s).';
    $h = $r['health'] ?? [];
    $free = (float)($h['diskFree'] ?? 0);
    $total = (float)($h['diskTotal'] ?? 0);
    if ($total > 0 && $free / $total < 0.10) $alerts['disk'] = sprintf('El disco del sistema está casi lleno: quedan %.1f GB.', $free / 1073741824);
    foreach (($r['temps'] ?? []) as $t) {
        if (!is_array($t)) continue;
        $level = heat($t);
        $what = PART[$t['kind'] ?? ''] ?? 'una pieza';
        if ($level === 'hot') $alerts['hot_' . ($t['kind'] ?? 'x')] = sprintf('Está caliente %s: %d °C.', $what, (int)round((float)$t['celsius']));
        elseif ($level === 'warm') $yellow[] = 'tibio';
    }
    $sup = $r['windows']['support']['state'] ?? (win_support($r['windows'] ?? [])['state'] ?? null);
    if ($sup === 'ended') $alerts['windows'] = 'Su ' . trim(($r['windows']['name'] ?? 'Windows') . ' ' . ($r['windows']['version'] ?? '')) . ' ya no recibe actualizaciones de seguridad.';
    if (in_array($sup, ['soon', 'esu'], true)) $yellow[] = 'windows';
    $score = (int)($h['score'] ?? 100);
    if ($score < 50) $alerts['health'] = "La salud de la PC bajó a $score/100.";
    elseif ($score < 75) $yellow[] = 'salud';
    if ((int)($r['updates']['windows'] ?? 0) > 0) $yellow[] = 'updates';
    $colour = $alerts ? 'red' : ($yellow ? 'yellow' : 'green');
    return [$alerts, $colour];
}

/** Opens the alerts that are new, closes the ones that went away; mails what's new. */
function sync_alerts(array $device, array $now): void {
    $pdo = db();
    $open = $pdo->prepare('SELECT id, kind FROM alerts WHERE device_id = ? AND closed IS NULL');
    $open->execute([$device['id']]);
    $was = [];
    foreach ($open->fetchAll() as $a) $was[$a['kind']] = (int)$a['id'];
    $fresh = [];
    foreach ($now as $kind => $text) {
        if (!isset($was[$kind])) {
            $pdo->prepare('INSERT INTO alerts (device_id, kind, text, opened) VALUES (?, ?, ?, ?)')->execute([$device['id'], $kind, $text, time()]);
            $fresh[] = $text;
        }
    }
    // What went away is closed (a report also closes "silent": the PC is back).
    foreach ($was as $kind => $id) {
        if (!isset($now[$kind])) $pdo->prepare('UPDATE alerts SET closed = ? WHERE id = ?')->execute([time(), $id]);
    }
    if ($fresh) {
        $client = client_name((int)$device['client_id']);
        mail_alert(
            "⚠ {$device['name']} ({$client})",
            "Tokkip encontró algo en la PC «{$device['name']}» de {$client}:\n\n• " . implode("\n• ", $fresh) .
            "\n\nVer la PC: " . base_url() . '/?pc=' . $device['id']
        );
    }
}

function client_name(int $id): string {
    $s = db()->prepare('SELECT name FROM clients WHERE id = ?');
    $s->execute([$id]);
    return (string)($s->fetchColumn() ?: 'sin cliente');
}

function base_url(): string {
    return 'https://' . (setting('host') ?: 'tkhlty.loperstack.com');
}

// ── Mail: straight SMTP over TLS to the mailbox's own server ──

function mail_alert(string $subject, string $body): bool {
    $to = setting('alert_to');
    $user = setting('smtp_user');
    $pass = setting('smtp_pass');
    if (!$to || !$user || !$pass) return false;
    return smtp_send(setting('smtp_host') ?: 'smtp.hostinger.com', (int)(setting('smtp_port') ?: 465), $user, $pass, $to, $subject, $body);
}

function smtp_send(string $host, int $port, string $user, string $pass, string $to, string $subject, string $body): bool {
    $fp = @stream_socket_client("ssl://$host:$port", $errno, $err, 15);
    if (!$fp) return false;
    stream_set_timeout($fp, 15);
    $read = function () use ($fp): string {
        $out = '';
        while (($line = fgets($fp, 515)) !== false) {
            $out .= $line;
            if (strlen($line) < 4 || $line[3] === ' ') break;
        }
        return $out;
    };
    $say = function (string $cmd, string $want) use ($fp, $read): bool {
        if ($cmd !== '') fwrite($fp, $cmd . "\r\n");
        return str_starts_with($read(), $want);
    };
    $ok = $say('', '220')
        && $say('EHLO ' . (setting('host') ?: 'tkhlty.loperstack.com'), '250')
        && $say('AUTH LOGIN', '334')
        && $say(base64_encode($user), '334')
        && $say(base64_encode($pass), '235')
        && $say("MAIL FROM:<$user>", '250');
    foreach (preg_split('/[,;\s]+/', $to, -1, PREG_SPLIT_NO_EMPTY) as $rcpt) {
        $ok = $ok && $say("RCPT TO:<$rcpt>", '25');
    }
    $ok = $ok && $say('DATA', '354');
    if ($ok) {
        $headers = [
            'From: "Tokkip Healthy PC" <' . $user . '>',
            'To: ' . $to,
            'Subject: =?UTF-8?B?' . base64_encode($subject) . '?=',
            'Date: ' . date('r'),
            'MIME-Version: 1.0',
            'Content-Type: text/plain; charset=UTF-8',
            'Content-Transfer-Encoding: base64',
        ];
        $data = implode("\r\n", $headers) . "\r\n\r\n" . chunk_split(base64_encode($body)) . "\r\n.";
        $ok = $say($data, '250');
    }
    fwrite($fp, "QUIT\r\n");
    fclose($fp);
    return $ok;
}
