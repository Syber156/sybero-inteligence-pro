// OCR localizado por regiões usando Windows.Media.Ocr. Execução fora da thread de UI;
// o resultado volta à thread da plataforma por mensagem da janela.
// Desenvolvido por Marcelo de Oliveira Lima
#include "ocr_channel.h"

#include <flutter/standard_method_codec.h>

#pragma warning(push, 0)
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.Graphics.Imaging.h>
#include <winrt/Windows.Media.Ocr.h>
#include <winrt/Windows.Storage.h>
#include <winrt/Windows.Storage.Streams.h>
#pragma warning(pop)

#include <algorithm>
#include <thread>
#include <vector>

namespace {

struct RegionArg {
  std::string id;
  double x, y, w, h;
};

double Num(const flutter::EncodableMap& m, const char* k) {
  auto it = m.find(flutter::EncodableValue(k));
  if (it == m.end()) return 0.0;
  if (auto d = std::get_if<double>(&it->second)) return *d;
  if (auto i = std::get_if<int32_t>(&it->second)) return static_cast<double>(*i);
  if (auto l = std::get_if<int64_t>(&it->second)) return static_cast<double>(*l);
  return 0.0;
}

std::string Str(const flutter::EncodableMap& m, const char* k) {
  auto it = m.find(flutter::EncodableValue(k));
  if (it == m.end()) return {};
  if (auto s = std::get_if<std::string>(&it->second)) return *s;
  return {};
}

std::wstring Widen(const std::string& s) {
  if (s.empty()) return {};
  int n = MultiByteToWideChar(CP_UTF8, 0, s.data(), static_cast<int>(s.size()), nullptr, 0);
  std::wstring w(n, L'\0');
  MultiByteToWideChar(CP_UTF8, 0, s.data(), static_cast<int>(s.size()), w.data(), n);
  return w;
}

void RunOcr(const std::string& path, const std::vector<RegionArg>& regions, flutter::EncodableMap& out) {
  using namespace winrt::Windows::Graphics::Imaging;
  using namespace winrt::Windows::Media::Ocr;
  using namespace winrt::Windows::Storage;
  auto engine = OcrEngine::TryCreateFromUserProfileLanguages();
  if (!engine) throw winrt::hresult_error(E_FAIL, L"Nenhum idioma de OCR instalado no Windows");
  auto file = StorageFile::GetFileFromPathAsync(winrt::hstring(Widen(path))).get();
  auto stream = file.OpenAsync(FileAccessMode::Read).get();
  auto decoder = BitmapDecoder::CreateAsync(stream).get();
  const uint32_t W = decoder.PixelWidth(), H = decoder.PixelHeight();
  const uint32_t maxDim = OcrEngine::MaxImageDimension();
  for (const auto& r : regions) {
    uint32_t rw = static_cast<uint32_t>(std::max(1.0, r.w * W)), rh = static_cast<uint32_t>(std::max(1.0, r.h * H));
    // Texto pequeno: amplia 2x (OCR mais confiável), respeitando o limite do mecanismo.
    uint32_t s = (rh < 40 && W * 2 <= 16384 && H * 2 <= 16384) ? 2 : 1;
    if (rw * s > maxDim || rh * s > maxDim) s = 1;
    BitmapTransform t;
    t.ScaledWidth(W * s);
    t.ScaledHeight(H * s);
    BitmapBounds b{};
    b.X = std::min(static_cast<uint32_t>(r.x * W) * s, W * s - 1);
    b.Y = std::min(static_cast<uint32_t>(r.y * H) * s, H * s - 1);
    b.Width = std::min(rw * s, W * s - b.X);
    b.Height = std::min(rh * s, H * s - b.Y);
    t.Bounds(b);
    auto bmp = decoder.GetSoftwareBitmapAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied, t,
                                              ExifOrientationMode::IgnoreExifOrientation, ColorManagementMode::DoNotColorManage).get();
    auto res = engine.RecognizeAsync(bmp).get();
    flutter::EncodableList lines;
    for (auto const& line : res.Lines()) lines.push_back(flutter::EncodableValue(winrt::to_string(line.Text())));
    out[flutter::EncodableValue(r.id)] = flutter::EncodableValue(lines);
  }
}

}  // namespace

OcrChannel::OcrChannel(flutter::BinaryMessenger* messenger, HWND hwnd) : hwnd_(hwnd) {
  channel_ = std::make_unique<flutter::MethodChannel<flutter::EncodableValue>>(
      messenger, "sybero/ocr", &flutter::StandardMethodCodec::GetInstance());
  channel_->SetMethodCallHandler([this](const flutter::MethodCall<flutter::EncodableValue>& call,
                                        std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result) {
    if (call.method_name() != "recognize") { result->NotImplemented(); return; }
    const auto* args = std::get_if<flutter::EncodableMap>(call.arguments());
    if (!args) { result->Error("args", "argumentos inválidos"); return; }
    std::string path = Str(*args, "path");
    std::vector<RegionArg> regions;
    auto it = args->find(flutter::EncodableValue("regions"));
    if (it != args->end()) {
      if (const auto* list = std::get_if<flutter::EncodableList>(&it->second)) {
        for (const auto& v : *list) {
          if (const auto* m = std::get_if<flutter::EncodableMap>(&v)) regions.push_back({Str(*m, "id"), Num(*m, "x"), Num(*m, "y"), Num(*m, "w"), Num(*m, "h")});
        }
      }
    }
    uint64_t id;
    {
      std::lock_guard<std::mutex> lock(mu_);
      id = next_id_++;
      pending_[id].result = std::move(result);
    }
    std::thread([this, id, path, regions]() {
      winrt::init_apartment(winrt::apartment_type::multi_threaded);
      flutter::EncodableMap out;
      std::string err;
      try {
        RunOcr(path, regions, out);
      } catch (winrt::hresult_error const& e) {
        err = winrt::to_string(e.message());
      } catch (...) {
        err = "falha desconhecida no OCR";
      }
      {
        std::lock_guard<std::mutex> lock(mu_);
        auto& p = pending_[id];
        p.lines = std::move(out);
        p.error = err;
        p.done = true;
      }
      PostMessage(hwnd_, kSyberoOcrDoneMessage, static_cast<WPARAM>(id), 0);
      winrt::uninit_apartment();
    }).detach();
  });
}

void OcrChannel::Complete(uint64_t id) {
  Pending p;
  {
    std::lock_guard<std::mutex> lock(mu_);
    auto it = pending_.find(id);
    if (it == pending_.end() || !it->second.done) return;
    p = std::move(it->second);
    pending_.erase(it);
  }
  if (!p.result) return;
  if (!p.error.empty()) p.result->Error("ocr", p.error);
  else p.result->Success(flutter::EncodableValue(p.lines));
}
