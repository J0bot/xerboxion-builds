// Le xion de l'ESP8266 (xion-3), 07.12.2026. RS-7 : « dans le xion il y a tout : la partie proche, le Wi-Fi, l'ESP-NOW, l'UART… ».
// Ce qu'il fait, sans rien d'autre :
//   · le Wi-Fi : il rejoint ton réseau (XION_WIFI) ; sinon il ouvre son point d'accès « <nom> » (mot de passe XION_AP_MDP) ;
//   · il se nomme : <nom>.local (mDNS) ;
//   · il se signale : un « bonjour » en UDP (port 8731, diffusion) toutes les 5 s, que xb xerbot écoute ;
//   · la partie proche : ESP-NOW, un « bonjour » diffusé toutes les 5 s, et la liste des voisins entendus (MAC, signal, quand) ;
//   · HTTP : / (qui il est, ses voisins, en JSON) et /healthz ;
//   · l'UART (115200) : son état en JSON toutes les 10 s, et « ? » pour le demander.
#include <ESP8266WiFi.h>
#include <ESP8266mDNS.h>
#include <ESP8266WebServer.h>
#include <WiFiUdp.h>
#include <espnow.h>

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

static String nom = strlen(XION_NOM) ? XION_NOM : "xion-3";
ESP8266WebServer web(80);
WiFiUDP udp;
const uint16_t PORT_BONJOUR = 8731;

struct Voisin { uint8_t mac[6]; int rssi; unsigned long vu; char nom[24]; };
Voisin voisins[16];
int nVoisins = 0;
unsigned long dernierBonjour = 0, dernierEtat = 0;
bool point = false;

String mac(const uint8_t *m) {
  char b[18];
  snprintf(b, sizeof b, "%02x:%02x:%02x:%02x:%02x:%02x", m[0], m[1], m[2], m[3], m[4], m[5]);
  return String(b);
}

void entendu(uint8_t *m, uint8_t *data, uint8_t len) {
  if (len < 5 || memcmp(data, "xion:", 5) != 0) return;
  int i = 0;
  for (; i < nVoisins; i++) if (memcmp(voisins[i].mac, m, 6) == 0) break;
  if (i == nVoisins) { if (nVoisins == 16) return; nVoisins++; memcpy(voisins[i].mac, m, 6); }
  voisins[i].vu = millis();
  voisins[i].rssi = WiFi.RSSI();
  int n = len - 5; if (n > 23) n = 23;
  memcpy(voisins[i].nom, data + 5, n); voisins[i].nom[n] = 0;
}

String etat() {
  String s = "{\"nom\":\"" + nom + "\",\"puce\":\"ESP8266\",\"mac\":\"" + WiFi.macAddress() + "\",";
  s += "\"wifi\":\"" + String(point ? "point d'accès" : "réseau") + "\",\"ip\":\"" + (point ? WiFi.softAPIP().toString() : WiFi.localIP().toString()) + "\",";
  s += "\"rssi\":" + String(point ? 0 : WiFi.RSSI()) + ",\"uptime\":" + String(millis() / 1000) + ",\"memoire\":" + String(ESP.getFreeHeap()) + ",\"voisins\":[";
  for (int i = 0; i < nVoisins; i++) {
    if (i) s += ",";
    s += "{\"mac\":\"" + mac(voisins[i].mac) + "\",\"nom\":\"" + String(voisins[i].nom) + "\",\"il_y_a\":" + String((millis() - voisins[i].vu) / 1000) + "}";
  }
  return s + "]}";
}

void setup() {
  Serial.begin(115200);
  delay(200);
  WiFi.mode(WIFI_AP_STA);
  WiFi.hostname(nom);
  if (strlen(XION_WIFI)) {
    WiFi.begin(XION_WIFI, XION_MDP);
    for (int i = 0; i < 40 && WiFi.status() != WL_CONNECTED; i++) delay(250);
  }
  if (WiFi.status() != WL_CONNECTED) {
    point = true;
    WiFi.softAP(nom.c_str(), strlen(XION_AP_MDP) >= 8 ? XION_AP_MDP : nullptr);
  } else {
    WiFi.softAPdisconnect(true);
    WiFi.mode(WIFI_STA);
  }
  MDNS.begin(nom.c_str());
  MDNS.addService("xion", "tcp", 80);
  web.on("/", []() { web.send(200, "application/json", etat()); });
  web.on("/healthz", []() { web.send(200, "application/json", "{\"status\":\"ok\",\"nom\":\"" + nom + "\"}"); });
  web.begin();
  udp.begin(PORT_BONJOUR);
  if (esp_now_init() == 0) {
    esp_now_set_self_role(ESP_NOW_ROLE_COMBO);
    esp_now_register_recv_cb(entendu);
    uint8_t tous[6] = {0xff, 0xff, 0xff, 0xff, 0xff, 0xff};
    esp_now_add_peer(tous, ESP_NOW_ROLE_COMBO, 0, nullptr, 0);
  }
  Serial.println(etat());
}

void loop() {
  MDNS.update();
  web.handleClient();
  unsigned long t = millis();
  if (t - dernierBonjour > 5000) {
    dernierBonjour = t;
    String b = "xion:" + nom;
    uint8_t tous[6] = {0xff, 0xff, 0xff, 0xff, 0xff, 0xff};
    esp_now_send(tous, (uint8_t *)b.c_str(), b.length());
    IPAddress diff = point ? IPAddress(192, 168, 4, 255) : IPAddress((uint32_t)WiFi.localIP() | ~(uint32_t)WiFi.subnetMask());
    udp.beginPacket(diff, PORT_BONJOUR);
    udp.print(etat());
    udp.endPacket();
  }
  if (t - dernierEtat > 10000) { dernierEtat = t; Serial.println(etat()); }
  while (Serial.available()) { if (Serial.read() == '?') Serial.println(etat()); }
}
