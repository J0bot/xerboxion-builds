// Xion reference firmware for the ESP8266 (Wemos D1 mini) and the ESP32 family (ESP32, C3, S3). Spec: https://github.com/J0bot/xion
//
//   Wi-Fi     joins XION_WIFI if given, else opens its own access point named after the device (password XION_AP_MDP, 8+ chars)
//   name      <name>.local (mDNS)
//   beacon    its status as JSON, broadcast in UDP on port 8731 every 5 s (what `xb xerbot` listens to)
//   HTTP      /  (status JSON: identity, CubionLink, neighbours)   /healthz
//   UART      115200 baud: status JSON every 10 s; commands, one per line: "?" (status), "ping", "wifi <ssid><TAB><password>" (stored
//             in EEPROM, then reboot; `xb xerbot wifi` sends this computer's Wi-Fi), "wifi-oublier"
//   commands  the same commands over HTTP: /cmd?l=<command> (Wi-Fi changes are refused there: serial only, the board in hand)
//   nearby    CubionLink v0.2 over ESP-NOW (https://github.com/J0bot/cubion, software/protocol/CubionLink-v0.md):
//               HELLO [MAGIC 0x3141592653589793 : 8][PI_DEPTH : 1][CFC_VERSION : 1][PROTOCOL_VERSION : 1][UID : 16][RESOURCES : 8][CRC : 2]
//               other packets [MAGIC : 8][TYPE : 1][TTL : 1][SRC_UID : 16][DST_UID : 16][...]
//               0x02 HEARTBEAT every 100 ms, 0x03 GOODBYE after 500 ms of silence, 0x04 PI (the digits beyond 16)
//   π         PI_DEPTH = year - 2000, stored in EEPROM; +1 only when the device crosses New Year (00:00 Europe/Zurich) powered on and
//             time-synchronised (NTP): a forgotten device keeps its count, which dates it. 9,080 digits of π in flash (pi_chiffres.h).
//   screen    an I2C OLED (SH1106/SSD1306 at 0x3C, D2 = SDA, D1 = SCL) always shows the π count and the year
//   UID       no ID ROM on this board: the MAC (6 bytes) + the chip id (4 bytes), zero-padded, last byte 0x82
//
// Build and flash: `xb xerbot flasher [--wifi NAME --mdp PASSWORD] [--nom xion-3]`, or PlatformIO directly
// (XION_NOM, XION_WIFI, XION_MDP, XION_AP_MDP as environment variables). Passwords never go into a file.
// No maintained Rust toolchain exists for the ESP8266; the ESP32 family gets the Rust implementation.
// (11.12.2026, RS-7 : « il a un ESP32 et xb xerbot flasher ne marche pas encore sur son truc ; il faut améliorer la commande pour les
// xerbots ») : le même xion pour la famille ESP32 (l'ESP32, le C3, le S3), choisi à la compilation (platformio.ini : un env par puce ;
// xb xerbot flasher demande sa puce à la carte et prend le bon env).
#if defined(ESP32)
#include <WiFi.h>
#include <ESPmDNS.h>
#include <WebServer.h>
#include <esp_now.h>
#include <esp_wifi.h>
typedef WebServer ServeurWeb;
#include <HTTPUpdateServer.h>
typedef HTTPUpdateServer ServeurMaj;
// un servo (ou un variateur) par le PWM matériel de l'ESP32 (LEDC, 50 Hz, 16 bits) : sans bibliothèque, le même sur l'ESP32, le C3 et le S3
class Servo {
  int broche = -1, canal = -1, mini = 544, maxi = 2400;
  static int prochain;
 public:
  void setPeriodHertz(int) {}
  void attach(int b, int mn, int mx) {
    broche = b; mini = mn; maxi = mx;
#if ESP_ARDUINO_VERSION_MAJOR >= 3
    ledcAttach(b, 50, 16);
#else
    canal = prochain++; ledcSetup(canal, 50, 16); ledcAttachPin(b, canal);
#endif
  }
  void writeMicroseconds(int us) {
    uint32_t d = (uint32_t)us * 65535UL / 20000UL;
#if ESP_ARDUINO_VERSION_MAJOR >= 3
    ledcWrite(broche, d);
#else
    ledcWrite(canal, d);
#endif
  }
  void write(int deg) { writeMicroseconds(mini + (maxi - mini) * constrain(deg, 0, 180) / 180); }
};
int Servo::prochain = 0;
#if defined(CONFIG_IDF_TARGET_ESP32C3)
#define PUCE "ESP32-C3"
#elif defined(CONFIG_IDF_TARGET_ESP32S3)
#define PUCE "ESP32-S3"
#elif defined(CONFIG_IDF_TARGET_ESP32S2)
#define PUCE "ESP32-S2"
#else
#define PUCE "ESP32"
#endif
#else
#include <ESP8266WiFi.h>
#include <ESP8266mDNS.h>
#include <ESP8266WebServer.h>
typedef ESP8266WebServer ServeurWeb;
#include <ESP8266HTTPUpdateServer.h>
typedef ESP8266HTTPUpdateServer ServeurMaj;
#define PUCE "ESP8266"
#endif
#include <WiFiUdp.h>
#if !defined(ESP32)
#include <espnow.h>
#endif
#include <EEPROM.h>
#include <Wire.h>
#include <time.h>
#include <U8g2lib.h>
#if !defined(ESP32)
#include <Servo.h>
#endif
#include "pi_chiffres.h"

#ifndef XION_NOM
#define XION_NOM "xion-3"
#endif
#ifndef XION_WIFI
#define XION_WIFI ""
#endif
#ifndef XION_MDP
#define XION_MDP ""
#endif
#ifndef XION_AP_MDP
#define XION_AP_MDP ""
#endif
#ifndef XION_CLE
#define XION_CLE ""   // (10.12) la clé du xion (xb xion cle-wifi) : rejoindre n'importe quel xion-* ; et celle de son propre point d'accès
#endif
// (10.12, RS-7 « n'importe quel objet du xion trouve un moyen de se connecter à un xion ») : 1 le Wi-Fi reçu ou compilé ; 2 un réseau du xion à
// portée (xion-*, xerboxion-*, xerbot-*) avec la clé du xion ; 3 son propre point d'accès (la clé du xion), et on regarde toutes les 10 min
// le nom avant tout ce qui s'en sert (11.12 : rejoindreUnXion l'utilisait avant sa déclaration, le firmware ne compilait plus)
static String nom = strlen(XION_NOM) ? XION_NOM : "xion-3";
static bool estXion(const String &s) { return s.startsWith("xion-") || s.startsWith("xerboxion-") || s.startsWith("xerbot-") || s.startsWith("bion-"); }
// (11.12, RS-7 : « c'est pas pour le xion, c'est pour le premier bion de xerboxion ») : un nom bion-N fait de la carte un bion (la D1 mini
// du cube de 64, son gyroscope) ; le même firmware, sa sorte dans son état et son bonjour
static const char *sorte() { return nom.startsWith("bion-") ? "bion" : "xion"; }
static bool rejoindreUnXion() {
  if (strlen(XION_CLE) < 8) return false;
  int n = WiFi.scanNetworks();
  int meilleur = -1;
  for (int i = 0; i < n; i++) if (estXion(WiFi.SSID(i)) && WiFi.SSID(i) != nom && (meilleur < 0 || WiFi.RSSI(i) > WiFi.RSSI(meilleur))) meilleur = i;
  if (meilleur < 0) return false;
  String s = WiFi.SSID(meilleur);
  Serial.println("{\"rejoint\":\"" + s + "\"}");
  WiFi.begin(s.c_str(), XION_CLE);
  for (int i = 0; i < 40 && WiFi.status() != WL_CONNECTED; i++) delay(250);
  return WiFi.status() == WL_CONNECTED;
}
static unsigned long dernierRegard = 0;

ServeurWeb web(80);
ServeurMaj maj;
WiFiUDP udp;
const uint16_t PORT_BONJOUR = 8731;

const uint8_t MAGIC[8] = {0x31, 0x41, 0x59, 0x26, 0x53, 0x58, 0x97, 0x93};
// l'année de cette version du firmware : la profondeur de départ (année − 2000) d'un appareil neuf
const int ANNEE_FW = (__DATE__[7] - '0') * 1000 + (__DATE__[8] - '0') * 100 + (__DATE__[9] - '0') * 10 + (__DATE__[10] - '0');
uint16_t piDepth = ANNEE_FW - 2000;   // le vrai nombre (jusqu'à 7 077 en 9077)
int anneeVue = 0;                     // l'année vue à l'heure pendant CE démarrage (0 = pas encore d'heure)
const uint8_t T_PI = 0x04;
U8G2_SH1106_128X64_NONAME_F_HW_I2C *oled = nullptr;
struct Memo { uint32_t magic; uint16_t depth; uint16_t annee; };
// le Wi-Fi reçu par le port série (xb xerbot wifi) : en EEPROM, à l'octet 16 ; il passe avant celui de la compilation
struct WifiMemo { uint32_t magic; char ssid[33]; char mdp[65]; };
WifiMemo wifiMemo;
// (11.12, RS-7 #5283 « lui donner le Wi-Fi de mon xion-1, puis celui de SILENTBEAST, en fait tous les Wi-Fi qu'il y a ; et s'il n'arrive à
// se connecter à rien, on se connecte à lui hors ligne, un code QR, et il prend le Wi-Fi de ton téléphone ou de ton ordi ») : 5 réseaux
// retenus (le plus récent d'abord ; la case 0 est l'ancienne place, à l'octet 16) ; au démarrage, le plus fort de ceux qui sont à portée
const int NB_WIFI = 5;
WifiMemo wifis[NB_WIFI];
int adrWifi(int k) { return 16 + k * (int)sizeof(WifiMemo); }
const int TAILLE_EEPROM = 16 + NB_WIFI * (int)sizeof(WifiMemo) + 16;
bool wifiValide(const WifiMemo &w) { return w.magic == 0x57494649 && w.ssid[0]; }
void lireWifis() { for (int k = 0; k < NB_WIFI; k++) { EEPROM.get(adrWifi(k), wifis[k]); if (!wifiValide(wifis[k])) memset(&wifis[k], 0, sizeof(WifiMemo)); } }
void ecrireWifis() { for (int k = 0; k < NB_WIFI; k++) EEPROM.put(adrWifi(k), wifis[k]); EEPROM.commit(); }
// un réseau de plus : le même nom remplace son mot de passe ; il passe en tête, le plus ancien sort s'il n'y a plus de place
void ajouterWifi(const String &ss, const String &mp) {
  WifiMemo w; memset(&w, 0, sizeof w); w.magic = 0x57494649;
  ss.toCharArray(w.ssid, sizeof w.ssid); mp.toCharArray(w.mdp, sizeof w.mdp);
  int ici = NB_WIFI - 1;
  for (int k = 0; k < NB_WIFI; k++) if (wifiValide(wifis[k]) && ss == wifis[k].ssid) { ici = k; break; }
  for (int k = ici; k > 0; k--) wifis[k] = wifis[k - 1];
  wifis[0] = w;
  ecrireWifis();
}
String listeWifis() {
  String s = "[";
  for (int k = 0; k < NB_WIFI; k++) if (wifiValide(wifis[k])) { if (s.length() > 1) s += ","; s += "\"" + String(wifis[k].ssid) + "\""; }
  return s + "]";   // jamais les mots de passe
}
// les réseaux connus à portée, du plus fort au plus faible ; le Wi-Fi de la compilation compte aussi
bool rejoindreConnus() {
  int n = WiFi.scanNetworks();
  bool essaye[24] = {false};
  for (int tour = 0; tour < 4; tour++) {
    int meilleur = -1; const char *mdp = nullptr;
    for (int i = 0; i < n && i < 24; i++) {
      if (essaye[i]) continue;
      String v = WiFi.SSID(i); const char *m = nullptr;
      for (int k = 0; k < NB_WIFI; k++) if (wifiValide(wifis[k]) && v == wifis[k].ssid) { m = wifis[k].mdp; break; }
      if (!m && strlen(XION_WIFI) && v == XION_WIFI) m = XION_MDP;
      if (m && (meilleur < 0 || WiFi.RSSI(i) > WiFi.RSSI(meilleur))) { meilleur = i; mdp = m; }
    }
    if (meilleur < 0) return false;
    essaye[meilleur] = true;
    String s = WiFi.SSID(meilleur);
    Serial.println("{\"essaie\":\"" + s + "\"}");
    WiFi.begin(s.c_str(), mdp);
    for (int i = 0; i < 40 && WiFi.status() != WL_CONNECTED; i++) delay(250);
    if (WiFi.status() == WL_CONNECTED) return true;
  }
  return false;
}
String ligne;
uint8_t piByte() { return piDepth > 255 ? 255 : (uint8_t)piDepth; }
#define PI_DEPTH piByte()
const uint8_t CFC_VERSION = 0, PROTOCOL_VERSION = 0, T_HEARTBEAT = 0x02, T_GOODBYE = 0x03, LONG_HELLO = 37;
uint8_t UID[16];
uint8_t RESSOURCES[8];

struct Voisin { uint8_t uid[16]; uint8_t mac[6]; uint8_t depth; uint8_t commune; uint8_t res[8]; unsigned long vu; bool vivant; };
Voisin voisins[16];
int nVoisins = 0;
unsigned long dernierBonjour = 0, dernierEtat = 0, dernierBattement = 0;
bool point = false;
int aDireHello = 0;               // un HELLO à envoyer (hors du rappel ESP-NOW)
uint8_t perdu[16]; bool aDireAdieu = false;

uint16_t crc16(const uint8_t *d, int n) {
  uint16_t c = 0xFFFF;
  for (int i = 0; i < n; i++) { c ^= (uint16_t)d[i] << 8; for (int k = 0; k < 8; k++) c = (c & 0x8000) ? (c << 1) ^ 0x1021 : c << 1; }
  return c;
}

// les chiffres de π du MAGIC (un chiffre par quartet) jusqu'à la profondeur d
bool piCorrect(const uint8_t *m, int d) {
  for (int i = 0; i < d && i < 16; i++) {
    uint8_t a = (m[i / 2] >> (i % 2 ? 0 : 4)) & 0xF, b = (MAGIC[i / 2] >> (i % 2 ? 0 : 4)) & 0xF;
    if (a != b) return false;
  }
  return true;
}

uint8_t tous[6] = {0xff, 0xff, 0xff, 0xff, 0xff, 0xff};

void envoyerPi();
void envoyerHello() {
  uint8_t p[LONG_HELLO];
  memcpy(p, MAGIC, 8); p[8] = PI_DEPTH; p[9] = CFC_VERSION; p[10] = PROTOCOL_VERSION;
  memcpy(p + 11, UID, 16); memcpy(p + 27, RESSOURCES, 8);
  uint16_t c = crc16(p, 35); p[35] = c >> 8; p[36] = c & 0xFF;
  esp_now_send(tous, p, LONG_HELLO);
  envoyerPi();
}

void envoyerPaquet(uint8_t type, const uint8_t *dst, const uint8_t *charge, int n);
void envoyerPi() {
  if (piDepth <= 16) return;
  uint8_t c[202];
  c[0] = piDepth >> 8; c[1] = piDepth & 0xFF;
  int n = min((int)piDepth - 16, 200);
  for (int k = 0; k < n; k++) c[2 + k] = pgm_read_byte(PI_CHIFFRES + 16 + k);
  envoyerPaquet(T_PI, nullptr, c, 2 + n);
}

void envoyerPaquet(uint8_t type, const uint8_t *dst, const uint8_t *charge, int n) {
  uint8_t p[250];
  memcpy(p, MAGIC, 8); p[8] = type; p[9] = 64;
  memcpy(p + 10, UID, 16);
  if (dst) memcpy(p + 26, dst, 16); else memset(p + 26, 0xFF, 16);
  if (n > 0) memcpy(p + 42, charge, n);
  esp_now_send(tous, p, 42 + n);
}

String hex(const uint8_t *d, int n) { String s; char b[3]; for (int i = 0; i < n; i++) { snprintf(b, 3, "%02x", d[i]); s += b; } return s; }

String mac(const uint8_t *m) {
  char b[18];
  snprintf(b, sizeof b, "%02x:%02x:%02x:%02x:%02x:%02x", m[0], m[1], m[2], m[3], m[4], m[5]);
  return String(b);
}

int trouver(const uint8_t *uid) { for (int i = 0; i < nVoisins; i++) if (memcmp(voisins[i].uid, uid, 16) == 0) return i; return -1; }

void entendu(uint8_t *m, uint8_t *data, uint8_t len);
#if defined(ESP32)
#if ESP_ARDUINO_VERSION_MAJOR >= 3
void entendu32(const esp_now_recv_info_t *info, const uint8_t *data, int len) { entendu((uint8_t *)info->src_addr, (uint8_t *)data, (uint8_t)len); }
#else
void entendu32(const uint8_t *m, const uint8_t *data, int len) { entendu((uint8_t *)m, (uint8_t *)data, (uint8_t)len); }
#endif
#endif
void entendu(uint8_t *m, uint8_t *data, uint8_t len) {
  if (len < 10 || memcmp(data, MAGIC, 2) != 0) return;   // pas même « 3.1 » : ce n'est pas du CubionLink
  if (len == LONG_HELLO) {
    uint16_t c = crc16(data, 35);
    if (data[35] != (c >> 8) || data[36] != (c & 0xFF)) return;
    uint8_t commune = min(data[8], PI_DEPTH);
    if (!piCorrect(data, commune)) return;               // π faux à la profondeur commune : on ne s'amarre pas
    int i = trouver(data + 11);
    if (i < 0) { if (nVoisins == 16) return; i = nVoisins++; aDireHello = 1; }
    else if (!voisins[i].vivant) aDireHello = 1;
    memcpy(voisins[i].uid, data + 11, 16); memcpy(voisins[i].mac, m, 6); memcpy(voisins[i].res, data + 27, 8);
    voisins[i].depth = data[8]; voisins[i].commune = commune; voisins[i].vu = millis(); voisins[i].vivant = true;
    return;
  }
  if (len < 42 || memcmp(data, MAGIC, 8) != 0) return;
  int i = trouver(data + 10);
  if (data[8] == T_PI && i >= 0 && len >= 44) {
    // [profondeur : 2][les chiffres 17… en ASCII] : on vérifie jusqu'à la profondeur commune
    uint16_t sa = (data[42] << 8) | data[43];
    uint16_t commune = min(sa, piDepth);
    int n = min((int)commune - 16, len - 44);
    for (int k = 0; k < n; k++) if (data[44 + k] != (char)pgm_read_byte(PI_CHIFFRES + 16 + k)) { voisins[i].vivant = false; return; }
    voisins[i].commune = commune > 255 ? 255 : commune;
    return;
  }
  if (data[8] == T_HEARTBEAT && i >= 0) { voisins[i].vu = millis(); if (!voisins[i].vivant) aDireHello = 1; voisins[i].vivant = true; }
  if (data[8] == T_GOODBYE && len >= 58) { int j = trouver(data + 42); if (j >= 0) voisins[j].vivant = false; }
}

// (11.12.2026, RS-7 : « le cube fait comme des runes, un gyroscope dedans : je vais contrôler la base roulante avec ça, et les bras ») : le
// gyroscope (GY-521 / MPU-6050, I2C 0x68 ou 0x69, sur le même bus que l'écran). Le roulis et le tangage (filtre complémentaire : les
// gyroscopes, recalés par la gravité), le lacet (les gyroscopes seuls : il dérive). 20 fois par seconde, en UDP diffusé sur le port 8733 :
// {"nom", "imu":[roulis, tangage, lacet], "gyro":[gx, gy, gz]} (degrés, degrés/s) : xb cube piloter s'en sert. « imu zero » : la pose
// d'ici devient le zéro.
const uint16_t PORT_IMU = 8733;
int imuAdr = -1;
float roulis = 0, tangage = 0, lacet = 0, gyro[3] = {0, 0, 0}, biais[3] = {0, 0, 0}, zeroR = 0, zeroT = 0;
unsigned long dernierImu = 0, dernierEnvoiImu = 0;
bool lireImu(float a[3], float g[3]) {
  Wire.beginTransmission(imuAdr); Wire.write(0x3B);
  if (Wire.endTransmission(false) != 0) return false;
  if (Wire.requestFrom(imuAdr, 14) != 14) return false;
  int16_t v[7]; for (int i = 0; i < 7; i++) { v[i] = (Wire.read() << 8) | Wire.read(); }
  for (int i = 0; i < 3; i++) { a[i] = v[i] / 16384.0f; g[i] = v[4 + i] / 131.0f; }
  return true;
}
// (11.12) les broches I2C de l'ESP8266 : D2 (SDA, GPIO4) et D1 (SCL, GPIO5) ; si rien ne répond, on essaie les deux fils inversés
bool i2cInverse = false;
void demarrerImu() {
  for (int essai = 0; essai < 2 && imuAdr < 0; essai++) {
#if !defined(ESP32)
    if (essai == 1) { i2cInverse = !i2cInverse; if (i2cInverse) Wire.begin(5, 4); else Wire.begin(4, 5); }
#else
    if (essai == 1) break;
#endif
    for (int adr : {0x68, 0x69}) {
      Wire.beginTransmission(adr); Wire.write(0x6B); Wire.write(0);
      if (Wire.endTransmission() == 0) { imuAdr = adr; break; }
    }
  }
  if (imuAdr < 0) return;
  delay(50);
  float a[3], g[3], s[3] = {0, 0, 0}; int n = 0;
  for (int i = 0; i < 200; i++) { if (lireImu(a, g)) { for (int k = 0; k < 3; k++) s[k] += g[k]; n++; } delay(2); }
  if (n) for (int k = 0; k < 3; k++) biais[k] = s[k] / n;
  if (lireImu(a, g)) { roulis = atan2f(a[1], a[2]) * 57.2958f; tangage = atan2f(-a[0], sqrtf(a[1] * a[1] + a[2] * a[2])) * 57.2958f; }
  dernierImu = millis();
}
void suivreImu() {
  if (imuAdr < 0 || millis() - dernierImu < 4) return;   // (11.12) 250 lectures par seconde (avant : 50) : le cube suit la main sans retard
  float a[3], g[3];
  float dt = (millis() - dernierImu) / 1000.0f; dernierImu = millis();
  if (!lireImu(a, g)) return;
  for (int k = 0; k < 3; k++) gyro[k] = g[k] - biais[k];
  float ra = atan2f(a[1], a[2]) * 57.2958f, ta = atan2f(-a[0], sqrtf(a[1] * a[1] + a[2] * a[2])) * 57.2958f;
  roulis = 0.96f * (roulis + gyro[0] * dt) + 0.04f * ra;
  tangage = 0.96f * (tangage + gyro[1] * dt) + 0.04f * ta;
  lacet += gyro[2] * dt;
}
String imuJson() { return "[" + String(roulis - zeroR, 1) + "," + String(tangage - zeroT, 1) + "," + String(lacet, 1) + "]"; }

String etat() {
  String s = "{\"nom\":\"" + nom + "\",\"sorte\":\"" + String(sorte()) + "\",\"puce\":\"" PUCE "\",\"mac\":\"" + WiFi.macAddress() + "\",";
  s += "\"wifi\":\"" + String(point ? "point d'accès" : "réseau") + "\",\"ip\":\"" + (point ? WiFi.softAPIP().toString() : WiFi.localIP().toString()) + "\",";
  s += "\"rssi\":" + String(point ? 0 : WiFi.RSSI()) + ",\"uptime\":" + String(millis() / 1000) + ",\"memoire\":" + String(ESP.getFreeHeap()) + ",";
  s += "\"cubionlink\":{\"version\":" + String(PROTOCOL_VERSION) + ",\"pi_depth\":" + String(piDepth) + ",\"annee\":" + String(anneeVue) + ",\"uid\":\"" + hex(UID, 16) + "\"},\"voisins\":[";
  bool prem = true;
  for (int i = 0; i < nVoisins; i++) {
    if (!voisins[i].vivant) continue;
    if (!prem) s += ",";
    prem = false;
    s += "{\"uid\":\"" + hex(voisins[i].uid, 16) + "\",\"mac\":\"" + mac(voisins[i].mac) + "\",\"pi_depth\":" + String(voisins[i].depth) + ",\"commune\":" + String(voisins[i].commune) + "}";
  }
  s += "]";
  if (imuAdr >= 0) s += ",\"imu\":" + imuJson();
  return s + "}";
}

// (11.12.2026, RS-7 : « on choisit comment le pin et tout ? c'est un ESP là ») : les servos et les variateurs (ESC) des moteurs brushless,
// la broche choisie dans la commande, comme sur la MKR :
//   esc p=D5 us=1000      un variateur sur D5 : 1000 µs = armé (à tenir 2-3 s : les bips), 1100 = il tourne doucement, jusqu'à 2000
//   servo p=D6 deg=90     un servo sur D6, de 0 à 180°
//   brancher p=D5 type=esc nom=m1 · mettre nom=m1 v=1100   (un nom pour une broche ; type esc ou servo)
//   stop                  tous les variateurs à 1000 µs (le moteur s'arrête, reste armé) · gpio : ce qui est branché
// Les broches : D5, D6, D7 (sûres) ; D3, D4, D8 jouent au démarrage (D8 doit rester basse) ; D1, D2 = l'écran (I2C) ; D0 sans PWM.
// Un variateur commence TOUJOURS à 1000 µs (jamais de gaz au branchement) ; un nombre hors 1000-2000 est ramené dans la plage.
struct Sortie { int gpio; bool esc; Servo s; char nom[12]; int v; };
Sortie sorties[6]; int nbSorties = 0;
// (11.12) l'homme mort : un variateur au-dessus de 1000 µs sans commande depuis `garde` ms (le câble arraché, le Wi-Fi coupé, le programme qui
// pilote planté) redescend seul à 1000 µs. 3 s par défaut ; « garde ms=10000 » le change (au plus 60 s ; jamais coupé).
unsigned long dernierOrdre = 0, garde = 3000;
#if defined(ESP32)
// l'ESP32 : les broches par leur numéro (p=13, p=G13, p=GPIO13) ; seulement celles qui sont sûres en sortie sur cette puce
#if defined(CONFIG_IDF_TARGET_ESP32C3)
const int SURES[] = {3, 4, 5, 6, 7, 10};
#define SURES_TXT "3 4 5 6 7 10"
#elif defined(CONFIG_IDF_TARGET_ESP32S3)
const int SURES[] = {4, 5, 6, 7, 15, 16, 17, 18};
#define SURES_TXT "4 5 6 7 15 16 17 18"
#else
const int SURES[] = {13, 14, 25, 26, 27, 32, 33};
#define SURES_TXT "13 14 25 26 27 32 33"
#endif
int gpioDe(const String &p0) {
  String p = p0; p.toUpperCase(); p.replace("GPIO", ""); p.replace("G", "");
  if (p.length() == 0 || p.length() > 2) return -1;
  int g = p.toInt();
  if (g == 0 && p != "0") return -1;
  for (int s : SURES) if (s == g && g != SDA && g != SCL) return g;
  return -2;   // une broche qui existe peut-être, mais pas sûre ici
}
#else
int gpioDe(const String &p) {
  const int g[9] = {16, 5, 4, 0, 2, 14, 12, 13, 15};
  if (p.length() == 2 && (p[0] == 'D' || p[0] == 'd') && p[1] >= '0' && p[1] <= '8') return g[p[1] - '0'];
  return -1;
}
#define SURES_TXT "D5 D6 D7"
#endif
String arg(const String &l, const char *k) {
  String c = String(" ") + k + "="; int i = (" " + l).indexOf(c);
  if (i < 0) return "";
  int d = i + c.length() - 1, f = l.indexOf(' ', d);
  return f < 0 ? l.substring(d) : l.substring(d, f);
}
Sortie *sortieSur(int gpio, bool esc, const String &nom) {
  for (int i = 0; i < nbSorties; i++) if (sorties[i].gpio == gpio) return &sorties[i];
  if (nbSorties >= 6) return nullptr;
  Sortie &o = sorties[nbSorties++];
  o.gpio = gpio; o.esc = esc; o.v = esc ? 1000 : 90;
  memset(o.nom, 0, sizeof o.nom); nom.toCharArray(o.nom, sizeof o.nom);
#if defined(ESP32)
  o.s.setPeriodHertz(50);
#endif
  o.s.attach(gpio, esc ? 1000 : 544, esc ? 2000 : 2400);
  if (esc) o.s.writeMicroseconds(1000); else o.s.write(90);
  return &o;
}
String mettre(Sortie *o, int v) {
  if (!o) return "{\"erreur\":\"6 sorties au plus\"}";
  if (o->esc) { v = constrain(v, 1000, 2000); o->s.writeMicroseconds(v); } else { v = constrain(v, 0, 180); o->s.write(v); }
  o->v = v;
  return "{\"ok\":\"" + String(o->esc ? "esc" : "servo") + "\",\"gpio\":" + String(o->gpio) + ",\"v\":" + String(v) + "}";
}
String moteur(const String &l) {
  dernierOrdre = millis();
  if (l.startsWith("garde")) { long ms = arg(l, "ms").toInt(); if (ms >= 500 && ms <= 60000) garde = ms; return "{\"ok\":\"garde\",\"ms\":" + String(garde) + "}"; }
  String p = arg(l, "p"); int g = gpioDe(p);
  bool esc = l.startsWith("esc");
  if (l.startsWith("esc") || l.startsWith("servo")) {
    if (g < 0) return "{\"erreur\":\"une broche sûre : " SURES_TXT "\"}";
#if !defined(ESP32)
    if (g == 4 || g == 5) return "{\"erreur\":\"D1 et D2 sont l'écran (I2C) : D5, D6 ou D7\"}";
    if (g == 16) return "{\"erreur\":\"D0 n'a pas de PWM : D5, D6 ou D7\"}";
#endif
    String v = arg(l, esc ? "us" : "deg");
    Sortie *o = sortieSur(g, esc, p);
    if (o && o->esc != esc) return "{\"erreur\":\"cette broche est déjà un " + String(o->esc ? "esc" : "servo") + "\"}";
    return v.length() ? mettre(o, v.toInt()) : mettre(o, esc ? 1000 : 90);
  }
  if (l.startsWith("brancher")) {
#if defined(ESP32)
    if (g < 0) return "{\"erreur\":\"une broche sûre : " SURES_TXT "\"}";
#else
    if (g < 0 || g == 4 || g == 5 || g == 16) return "{\"erreur\":\"p=D5, D6 ou D7\"}";
#endif
    String ty = arg(l, "type"); String nom = arg(l, "nom");
    Sortie *o = sortieSur(g, ty == "esc", nom.length() ? nom : p);
    if (!o) return "{\"erreur\":\"6 sorties au plus\"}";
    return "{\"ok\":\"brancher\",\"nom\":\"" + String(o->nom) + "\",\"gpio\":" + String(g) + ",\"type\":\"" + String(o->esc ? "esc" : "servo") + "\"}";
  }
  if (l.startsWith("mettre")) {
    String nom = arg(l, "nom");
    for (int i = 0; i < nbSorties; i++) if (nom == sorties[i].nom) return mettre(&sorties[i], arg(l, "v").toInt());
    return "{\"erreur\":\"aucune sortie nommée " + nom + " (brancher p=D5 type=esc nom=" + nom + ")\"}";
  }
  if (l == "stop") { for (int i = 0; i < nbSorties; i++) if (sorties[i].esc) mettre(&sorties[i], 1000); return "{\"ok\":\"stop\"}"; }
  if (l == "gpio") {
    String s = "{\"sorties\":[";
    for (int i = 0; i < nbSorties; i++) s += String(i ? "," : "") + "{\"nom\":\"" + sorties[i].nom + "\",\"gpio\":" + String(sorties[i].gpio) + ",\"type\":\"" + (sorties[i].esc ? "esc" : "servo") + "\",\"v\":" + String(sorties[i].v) + "}";
#if defined(ESP32)
    return s + "],\"puce\":\"" PUCE "\",\"sures\":\"" SURES_TXT "\",\"ecran\":\"" + String(SDA) + " " + String(SCL) + "\"}";
#else
    return s + "],\"sures\":\"D5 D6 D7\",\"demarrage\":\"D3 D4 D8\",\"ecran\":\"D1 D2\"}";
#endif
  }
  return "";
}

// Une commande (une ligne), d'où qu'elle vienne : le port série (serie = vrai) ou HTTP (/cmd?l=…). Le Wi-Fi ne se change que par le port
// série : il faut tenir la carte en main ; par le réseau, n'importe qui sur le même Wi-Fi pourrait la débrancher de son réseau.
String commande(const String &ligne, bool serie, bool cleOk = true) {
  if (ligne == "?" || ligne == "etat") return etat();
  if (ligne.startsWith("esc") || ligne.startsWith("servo") || ligne.startsWith("brancher") || ligne.startsWith("mettre") || ligne == "stop" || ligne == "gpio" || ligne.startsWith("garde")) {
    // par le réseau, les moteurs demandent la clé du xion (cle=…) quand la carte en a une ; « stop » et « gpio » jamais
    if (!serie && !cleOk && ligne != "stop" && ligne != "gpio") return "{\"refuse\":\"les moteurs par le réseau demandent la clé du xion (cle=)\"}";
    return moteur(ligne);
  }
  if (ligne == "ping") return "{\"pong\":" + String(millis()) + "}";
  if (ligne == "imu") return imuAdr < 0 ? "{\"imu\":null,\"erreur\":\"pas de gyroscope (MPU-6050 en 0x68 ou 0x69, sur SDA/SCL)\"}" : "{\"imu\":" + imuJson() + ",\"gyro\":[" + String(gyro[0], 1) + "," + String(gyro[1], 1) + "," + String(gyro[2], 1) + "]}";
  // (11.12, bion-1 sans « imu ») : qui répond sur le bus I2C (SDA D2, SCL D1 sur la D1 mini) ; le MPU-6050 est en 0x68 (AD0 en l'air ou à GND) ou 0x69
  if (ligne == "i2c") {
    String s = "{\"i2c\":[";
    bool prem = true;
    for (int a = 1; a < 127; a++) { Wire.beginTransmission(a); if (Wire.endTransmission() == 0) { if (!prem) s += ","; prem = false; char h[8]; snprintf(h, sizeof h, "\"0x%02X\"", a); s += h; } }
    return s + "],\"gyroscope\":" + String(imuAdr < 0 ? "false" : "true") + ",\"fils\":\"" + String(i2cInverse ? "inversés (SDA sur D1, SCL sur D2)" : "SDA sur D2, SCL sur D1") + "\"}";
  }
  if (ligne == "wifis") return "{\"wifis\":" + listeWifis() + "}";
  if (ligne == "imu zero") { zeroR = roulis; zeroT = tangage; lacet = 0; return "{\"ok\":\"imu zero\"}"; }
  if (ligne.startsWith("wifi ") || ligne == "wifi-oublier") {
    if (!serie) return "{\"refuse\":\"le Wi-Fi se change par le port série\"}";
    if (ligne == "wifi-oublier") {
      memset(wifis, 0, sizeof wifis); ecrireWifis();
      Serial.println("{\"ok\":\"wifi-oublier\"}");
      delay(200);
      ESP.restart();
    }
    int tab = ligne.indexOf('\t');
    String ss = tab > 5 ? ligne.substring(5, tab) : ligne.substring(5);
    String mp = tab > 5 ? ligne.substring(tab + 1) : "";
    ajouterWifi(ss, mp);   // (11.12) il s'ajoute aux autres (5 au plus), il ne les remplace plus
    Serial.println("{\"ok\":\"wifi\",\"ssid\":\"" + ss + "\",\"connus\":" + listeWifis() + "}");   // jamais le mot de passe
    delay(200);
    ESP.restart();
  }
  if (ligne.length() == 0) return "";
  return "{\"inconnu\":\"" + ligne + "\"}";
}

void setup() {
  Serial.begin(115200);
  delay(200);
  EEPROM.begin(TAILLE_EEPROM);
  lireWifis();
#if defined(ESP32)
  WiFi.setHostname(nom.c_str());
  WiFi.mode(WIFI_AP_STA);
#else
  WiFi.mode(WIFI_AP_STA);
  WiFi.hostname(nom);
#endif
  rejoindreConnus();
  if (WiFi.status() != WL_CONNECTED) rejoindreUnXion();
  if (WiFi.status() != WL_CONNECTED) {
    point = true;
    const char *cleAp = strlen(XION_CLE) >= 8 ? XION_CLE : (strlen(XION_AP_MDP) >= 8 ? XION_AP_MDP : nullptr);
    WiFi.softAP(nom.c_str(), cleAp);
  } else {
    WiFi.softAPdisconnect(true);
    WiFi.mode(WIFI_STA);
  }
  MDNS.begin(nom.c_str());
  MDNS.addService("xion", "tcp", 80);
  web.on("/", []() { web.send(200, "application/json", etat()); });
  web.on("/cmd", []() { web.send(200, "application/json", commande(web.arg("l"), false, strlen(XION_CLE) == 0 || web.arg("cle") == XION_CLE)); });
  // (11.12) donner un Wi-Fi au bion : depuis son point d'accès (on y est entré avec sa clé : le code QR), ou avec la clé du xion
  web.on("/wifi", []() {
    bool permis = (point && (strlen(XION_CLE) >= 8 || strlen(XION_AP_MDP) >= 8)) || (strlen(XION_CLE) >= 8 && web.arg("cle") == XION_CLE);
    if (!permis) { web.send(403, "application/json", "{\"refuse\":\"un Wi-Fi se donne depuis le point d'acces du bion, ou avec la cle du xion\"}"); return; }
    if (web.hasArg("ssid") && web.arg("ssid").length()) {
      ajouterWifi(web.arg("ssid"), web.arg("mdp"));
      web.send(200, "text/html; charset=utf-8", "<meta name=viewport content='width=device-width'><body style='background:#000;color:#ccc;font-family:monospace'><p>&#10003; " + nom + " retient " + web.arg("ssid") + " ; il redemarre et le rejoint.</p></body>");
      delay(400);
      ESP.restart();
      return;
    }
    int n = WiFi.scanNetworks();
    String o;
    for (int i = 0; i < n && i < 20; i++) { String v = WiFi.SSID(i); v.replace("'", "&#39;"); v.replace("<", "&lt;"); o += "<option value='" + v + "'>"; }
    web.send(200, "text/html; charset=utf-8", "<meta name=viewport content='width=device-width'><body style='background:#000;color:#ccc;font-family:monospace;padding:16px'><h3>&#9671; " + nom + " : un Wi-Fi</h3><p>connus : " + listeWifis() + "</p><form method=post><p><input name=ssid list=r placeholder='le nom du Wi-Fi (ton telephone, ton ordi)' style='width:100%'><datalist id=r>" + o + "</datalist></p><p><input name=mdp type=password placeholder='son mot de passe' style='width:100%'></p><input type=hidden name=cle value='" + String(strlen(XION_CLE) >= 8 && web.arg("cle") == XION_CLE ? XION_CLE : "") + "'><p><button>retenir et rejoindre</button></p></form></body>");
  });
  // (11.12, RS-7 « le dernier flash par le câble avant longtemps ») : la mise à jour par le Wi-Fi, protégée par la clé du xion
  if (strlen(XION_CLE) >= 8) maj.setup(&web, "/maj", "xion", XION_CLE);
  web.on("/healthz", []() { web.send(200, "application/json", "{\"status\":\"ok\",\"nom\":\"" + nom + "\"}"); });
  web.begin();
  udp.begin(PORT_BONJOUR);
  Memo mm; EEPROM.get(0, mm);
  if (mm.magic == 0x3141) piDepth = mm.depth; else { mm = {0x3141, piDepth, (uint16_t)ANNEE_FW}; EEPROM.put(0, mm); EEPROM.commit(); }
#if defined(ESP32)
  configTzTime("CET-1CEST,M3.5.0,M10.5.0/3", "pool.ntp.org", "time.google.com");
#else
  configTime("CET-1CEST,M3.5.0,M10.5.0/3", "pool.ntp.org", "time.google.com");
#endif
#if defined(ESP32)
  Wire.begin(SDA, SCL);
#else
  Wire.begin(4, 5);
#endif
  Wire.setClock(400000);   // l'I2C rapide (le MPU-6050 et l'OLED le tiennent) : une lecture du gyroscope en ~0,4 ms
  demarrerImu();
  Wire.beginTransmission(0x3C);
  if (Wire.endTransmission() == 0) { oled = new U8G2_SH1106_128X64_NONAME_F_HW_I2C(U8G2_R0); oled->begin(); }
  // l'UID (128 bits) : la MAC et l'identifiant de la puce ; les ressources (v0) : 1 cœur, RAM < 1 Mo (1), stockage < 1 Go (2)
  uint8_t m6[6]; WiFi.macAddress(m6); memset(UID, 0, 16); memcpy(UID, m6, 6);
#if defined(ESP32)
  uint32_t id = (uint32_t)(ESP.getEfuseMac() >> 16);
#else
  uint32_t id = ESP.getChipId();
#endif
  memcpy(UID + 6, &id, 4); UID[15] = 0x82;
  memset(RESSOURCES, 0, 8); RESSOURCES[0] = 0x01 | (1 << 4); RESSOURCES[1] = 0x02;
#if defined(ESP32)
  if (esp_now_init() == ESP_OK) {
    esp_now_register_recv_cb(entendu32);
    esp_now_peer_info_t pair = {};
    memcpy(pair.peer_addr, tous, 6); pair.channel = 0; pair.encrypt = false; pair.ifidx = WIFI_IF_STA;
    esp_now_add_peer(&pair);
  }
#else
  if (esp_now_init() == 0) {
    esp_now_set_self_role(ESP_NOW_ROLE_COMBO);
    esp_now_register_recv_cb(entendu);
    esp_now_add_peer(tous, ESP_NOW_ROLE_COMBO, 0, nullptr, 0);
  }
#endif
  envoyerHello();   // le premier message : π
  Serial.println(etat());
}

void loop() {
  // (11.12) le gyroscope branché après le démarrage (ou un faux contact) : on le cherche toutes les 5 s tant qu'il n'est pas là
  static unsigned long dernierEssaiImu = 0;
  if (imuAdr < 0 && millis() - dernierEssaiImu > 5000) { dernierEssaiImu = millis(); demarrerImu(); }
  // l'homme mort des variateurs
  if (millis() - dernierOrdre > garde) {
    bool coupe = false;
    for (int i = 0; i < nbSorties; i++) if (sorties[i].esc && sorties[i].v > 1000) { mettre(&sorties[i], 1000); coupe = true; }
    if (coupe) Serial.println("{\"securite\":\"plus de commande depuis " + String(garde) + " ms : les variateurs a 1000 us\"}");
  }
  // (10.12) en point d'accès faute de mieux : toutes les 10 minutes, un réseau du xion est-il revenu ? (le point d'accès reste ouvert pendant le scan)
  // (11.12) toutes les minutes en point d'accès (si personne n'y est branché) : un réseau connu, puis un xion
  if (point && WiFi.softAPgetStationNum() == 0 && millis() - dernierRegard > 60000UL) {
    dernierRegard = millis();
    if (rejoindreConnus() || (strlen(XION_CLE) >= 8 && rejoindreUnXion())) { point = false; WiFi.softAPdisconnect(true); WiFi.mode(WIFI_STA); }
  }
  // (11.12) le réseau perdu depuis 30 s : un autre réseau connu ; sinon le point d'accès (on peut toujours le joindre)
  static unsigned long perduDepuis = 0;
  if (!point && WiFi.status() != WL_CONNECTED) {
    if (!perduDepuis) perduDepuis = millis();
    if (millis() - perduDepuis > 30000UL) {
      perduDepuis = 0;
      if (!rejoindreConnus() && !rejoindreUnXion()) {
        point = true; WiFi.mode(WIFI_AP_STA);
        const char *cleAp = strlen(XION_CLE) >= 8 ? XION_CLE : (strlen(XION_AP_MDP) >= 8 ? XION_AP_MDP : nullptr);
        WiFi.softAP(nom.c_str(), cleAp);
        dernierRegard = millis();
      }
    }
  } else perduDepuis = 0;
#if !defined(ESP32)
  MDNS.update();
#endif
  web.handleClient();
  unsigned long t = millis();
  suivreImu();
  if (imuAdr >= 0 && t - dernierEnvoiImu >= 10) {   // (11.12, RS-7 « une souris, ça a combien de ms ? ») : 100 envois par seconde (avant : 20)
    dernierEnvoiImu = t;
    IPAddress diff = point ? IPAddress(192, 168, 4, 255) : IPAddress((uint32_t)WiFi.localIP() | ~(uint32_t)WiFi.subnetMask());
    udp.beginPacket(diff, PORT_IMU);
    udp.print("{\"nom\":\"" + nom + "\",\"imu\":" + imuJson() + ",\"gyro\":[" + String(gyro[0], 1) + "," + String(gyro[1], 1) + "," + String(gyro[2], 1) + "]}");
    udp.endPacket();
  }
  if (aDireHello) { aDireHello = 0; delay(random(1, 40)); envoyerHello(); }
  if (t - dernierBattement >= 100) {
    dernierBattement = t;
    envoyerPaquet(T_HEARTBEAT, nullptr, nullptr, 0);
    for (int i = 0; i < nVoisins; i++) {
      if (voisins[i].vivant && t - voisins[i].vu > 500) {   // 5 battements manqués : débranché
        voisins[i].vivant = false;
        envoyerPaquet(T_GOODBYE, nullptr, voisins[i].uid, 16);
      }
    }
  }
  if (t - dernierBonjour > 5000) {
    dernierBonjour = t;
    envoyerHello();   // pour qui arrive (et pour xb) ; la spec fait HELLO au branchement, ici le « branchement » est radio
    IPAddress diff = point ? IPAddress(192, 168, 4, 255) : IPAddress((uint32_t)WiFi.localIP() | ~(uint32_t)WiFi.subnetMask());
    udp.beginPacket(diff, PORT_BONJOUR);
    udp.print(etat());
    udp.endPacket();
  }
  if (t - dernierEtat > 10000) { dernierEtat = t; Serial.println(etat()); }
  static unsigned long dernierPi = 0;
  if (t - dernierPi > 1000) {
    dernierPi = t;
    time_t now = time(nullptr);
    struct tm lt; localtime_r(&now, &lt);
    int an = lt.tm_year + 1900;
    if (an >= 2026) {
      if (anneeVue && an == anneeVue + 1) {   // le Nouvel An, passé allumé et à l'heure : un chiffre de π de plus
        piDepth++;
        Memo mm = {0x3141, piDepth, (uint16_t)an}; EEPROM.put(0, mm); EEPROM.commit();
        envoyerHello();
      }
      anneeVue = an;
    }
    if (oled) {   // l'écran : le nombre de chiffres de π, en grand, et l'année
      oled->clearBuffer();
      oled->setFont(u8g2_font_logisoso32_tn);
      String d = String(piDepth);
      oled->drawStr((128 - oled->getStrWidth(d.c_str())) / 2, 40, d.c_str());
      oled->setFont(u8g2_font_6x10_tf);
      char l[40];
      snprintf(l, sizeof l, "pi %c%c%c%c%c%c%c%c%c  %s", pgm_read_byte(PI_CHIFFRES), '.', pgm_read_byte(PI_CHIFFRES + 1), pgm_read_byte(PI_CHIFFRES + 2), pgm_read_byte(PI_CHIFFRES + 3), pgm_read_byte(PI_CHIFFRES + 4), pgm_read_byte(PI_CHIFFRES + 5), pgm_read_byte(PI_CHIFFRES + 6), pgm_read_byte(PI_CHIFFRES + 7), anneeVue ? String(anneeVue).c_str() : "----");
      oled->drawStr(0, 60, l);
      oled->drawStr(0, 9, nom.c_str());
      oled->sendBuffer();
    }
  }
  // le port série : des commandes, une par ligne (xb les envoie) : « ? » l'état ; « wifi <ssid><TAB><mot de passe> » ; « wifi-oublier »
  while (Serial.available()) {
    char c = Serial.read();
    if (c == '?' && ligne.length() == 0) { Serial.println(etat()); continue; }
    if (c == '\r') continue;
    if (c != '\n') { if (ligne.length() < 128) ligne += c; continue; }
    Serial.println(commande(ligne, true));
    ligne = "";
  }
}
