// Canal de OCR via API oficial Windows.Media.Ocr (offline, idiomas instalados no sistema).
// Desenvolvido por Marcelo de Oliveira Lima
#ifndef RUNNER_OCR_CHANNEL_H_
#define RUNNER_OCR_CHANNEL_H_

#include <flutter/binary_messenger.h>
#include <flutter/encodable_value.h>
#include <flutter/method_channel.h>
#include <windows.h>

#include <cstdint>
#include <map>
#include <memory>
#include <mutex>
#include <string>

constexpr UINT kSyberoOcrDoneMessage = WM_APP + 0x51;

class OcrChannel {
 public:
  OcrChannel(flutter::BinaryMessenger* messenger, HWND hwnd);
  // Chamado na thread da plataforma ao receber kSyberoOcrDoneMessage.
  void Complete(uint64_t id);

 private:
  struct Pending {
    std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result;
    flutter::EncodableMap lines;
    std::string error;
    bool done = false;
  };
  std::unique_ptr<flutter::MethodChannel<flutter::EncodableValue>> channel_;
  HWND hwnd_;
  std::mutex mu_;
  std::map<uint64_t, Pending> pending_;
  uint64_t next_id_ = 1;
};

#endif  // RUNNER_OCR_CHANNEL_H_
