<?php
// Every 15 minutes (Hostinger's cron): PCs that stopped reporting become an
// alert (and an e-mail), and old history goes away. Only from the command line.

declare(strict_types=1);
if (PHP_SAPI !== 'cli') {
    http_response_code(404);
    exit;
}
require __DIR__ . '/lib.php';

$limit = time() - SILENT_HOURS * 3600;
$s = db()->prepare('SELECT * FROM devices WHERE paused = 0 AND last_seen IS NOT NULL AND last_seen < ?');
$s->execute([$limit]);
foreach ($s->fetchAll() as $d) {
    $open = db()->prepare("SELECT 1 FROM alerts WHERE device_id = ? AND kind = 'silent' AND closed IS NULL");
    $open->execute([$d['id']]);
    if ($open->fetchColumn()) continue;
    $hours = (int)floor((time() - (int)$d['last_seen']) / 3600);
    $text = "Lleva {$hours} horas sin reportarse (¿apagada, sin internet o desinstalaron Healthy PC?).";
    db()->prepare("INSERT INTO alerts (device_id, kind, text, opened) VALUES (?, 'silent', ?, ?)")->execute([$d['id'], $text, time()]);
    db()->prepare("UPDATE devices SET status = 'grey' WHERE id = ?")->execute([$d['id']]);
    $client = client_name((int)$d['client_id']);
    mail_alert("💤 {$d['name']} ({$client}) dejó de reportarse", "La PC «{$d['name']}» de {$client}:\n\n• {$text}\n\nVer la PC: " . base_url() . '/?pc=' . $d['id']);
}

$old = time() - KEEP_DAYS * 86400;
db()->prepare('DELETE FROM reports WHERE at < ?')->execute([$old]);
db()->prepare('DELETE FROM alerts WHERE closed IS NOT NULL AND closed < ?')->execute([$old]);
set_setting('cron_last', (string)time());
