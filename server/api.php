<?php
// The API Healthy PC talks to. Every call is a POST with JSON.
//   ?a=enroll  {code, name, info}          → {token, device, client}
//   ?a=report  (Bearer token) {report}     → {ok, colour}
//   ?a=doc     (Bearer token) {title, html} → {ok}       the technician's report
//   ?a=leave   (Bearer token)               → {ok}       the PC leaves the monitoring

declare(strict_types=1);
require __DIR__ . '/lib.php';

header('Content-Type: application/json; charset=utf-8');
header('Cache-Control: no-store');

function out(int $status, array $body): void {
    http_response_code($status);
    echo json_encode($body, JSON_UNESCAPED_UNICODE);
    exit;
}

if ($_SERVER['REQUEST_METHOD'] !== 'POST') out(405, ['error' => 'post']);
$raw = file_get_contents('php://input', false, null, 0, 2_000_000) ?: '';
$in = json_decode($raw, true);
if (!is_array($in)) out(400, ['error' => 'json']);

function device_from_token(): array {
    $auth = $_SERVER['HTTP_AUTHORIZATION'] ?? $_SERVER['REDIRECT_HTTP_AUTHORIZATION'] ?? '';
    if (!preg_match('/^Bearer\s+([a-f0-9]{64})$/i', $auth, $m)) out(401, ['error' => 'token']);
    $s = db()->prepare('SELECT * FROM devices WHERE token = ?');
    $s->execute([token_hash(strtolower($m[1]))]);
    $d = $s->fetch();
    if (!$d) out(401, ['error' => 'token']);
    return $d;
}

$a = $_GET['a'] ?? '';
try {
    switch ($a) {
        case 'enroll': {
            $code = strtoupper(trim((string)($in['code'] ?? '')));
            $s = db()->prepare('SELECT * FROM clients WHERE code = ?');
            $s->execute([$code]);
            $client = $s->fetch();
            if (!$client) {
                sleep(2); // slows down guessing
                out(404, ['error' => 'code']);
            }
            $name = mb_substr(trim((string)($in['name'] ?? 'PC')), 0, 80) ?: 'PC';
            $token = bin2hex(random_bytes(32));
            db()->prepare('INSERT INTO devices (client_id, name, token, created) VALUES (?, ?, ?, ?)')
                ->execute([$client['id'], $name, token_hash($token), time()]);
            out(200, ['token' => $token, 'device' => (int)db()->lastInsertId(), 'client' => $client['name']]);
        }
        case 'report': {
            $d = device_from_token();
            $r = $in['report'] ?? null;
            if (!is_array($r)) out(400, ['error' => 'report']);
            [$alerts, $colour] = judge($r);
            $body = json_encode($r, JSON_UNESCAPED_UNICODE);
            $now = time();
            db()->prepare('UPDATE devices SET last_seen = ?, last = ?, status = ?, name = COALESCE(?, name) WHERE id = ?')
                ->execute([$now, $body, $colour, isset($r['pc']['name']) ? mb_substr((string)$r['pc']['name'], 0, 80) : null, $d['id']]);
            // History: one row per report, enough for graphs; old ones go in the cron.
            db()->prepare('INSERT INTO reports (device_id, at, score, body) VALUES (?, ?, ?, ?)')
                ->execute([$d['id'], $now, (int)($r['health']['score'] ?? 0), $body]);
            if (!$d['paused']) sync_alerts($d, $alerts);
            out(200, ['ok' => true, 'colour' => $colour]);
        }
        case 'doc': {
            $d = device_from_token();
            $html = (string)($in['html'] ?? '');
            if ($html === '' || strlen($html) > 1_500_000) out(400, ['error' => 'html']);
            db()->prepare('INSERT INTO docs (device_id, at, title, html) VALUES (?, ?, ?, ?)')
                ->execute([$d['id'], time(), mb_substr((string)($in['title'] ?? 'Reporte'), 0, 120), $html]);
            out(200, ['ok' => true]);
        }
        case 'leave': {
            $d = device_from_token();
            db()->prepare('DELETE FROM devices WHERE id = ?')->execute([$d['id']]);
            out(200, ['ok' => true]);
        }
        default:
            out(404, ['error' => 'action']);
    }
} catch (Throwable $e) {
    error_log('tkhlty api: ' . $e->getMessage());
    out(500, ['error' => 'server']);
}
