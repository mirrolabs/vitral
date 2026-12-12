// SPDX-License-Identifier: AGPL-3.0-only
// The swapchain worker: takes the pictures the system composes for a display
// and lets them go at once. Vitral records its displays with Windows Graphics
// Capture, not through the driver, but the system still waits for the driver
// to take each picture before it composes the next one.
//
// Written from Microsoft's reference pages for EVT_IDD_CX_MONITOR_ASSIGN_SWAPCHAIN,
// IDARG_IN_SETSWAPCHAIN, IddCxSwapChainSetDevice,
// IddCxSwapChainReleaseAndAcquireBuffer, IDDCX_METADATA,
// IddCxSwapChainFinishedProcessingFrame, CreateDXGIFactory2,
// IDXGIFactory4::EnumAdapterByLuid and D3D11CreateDevice.
//
// The shape: the assign callback makes the Direct3D device and gives it to the
// swapchain, so that a failure there can still be answered with "abandon this
// swapchain"; then one thread per display loops on the swapchain, waiting on
// nothing but the system's "next picture" event, with a short timeout so that
// it sees a stop request in bounded time. Whatever ends the loop, the thread
// deletes the swapchain, which the driver owns once the assign callback has
// succeeded; deleting it lets the system offer a new one. The one exception
// is a swapchain the system deleted itself (Frames::Orphan).

#include "driver.h"

#include <d3d11.h>
#include <dxgi1_4.h>

#include <exception>

namespace vitral {

namespace {

// How long the worker waits for a picture before it looks for a stop
// request again: the longest a stop waits for the worker.
constexpr DWORD kWaitMs = 50;

// A COM interface pointer, released when it goes.
template <typename T>
class Com {
public:
    Com() = default;
    ~Com() {
        if (pointer_ != nullptr) {
            pointer_->Release();
        }
    }
    Com(const Com&) = delete;
    Com& operator=(const Com&) = delete;

    T* operator->() const { return pointer_; }
    T* Get() const { return pointer_; }
    T** Out() { return &pointer_; }
    void** Void() { return reinterpret_cast<void**>(&pointer_); }
    // Hands the reference over to the caller.
    T* Detach() {
        T* pointer = pointer_;
        pointer_ = nullptr;
        return pointer;
    }

private:
    T* pointer_ = nullptr;
};

}  // namespace

std::unique_ptr<Frames> Frames::Start(IDDCX_SWAPCHAIN swapchain, const LUID& render,
                                      HANDLE next_surface) {
    // The swapchain's pictures live on the graphics card that rendered them,
    // so the device must be made on that card: the adapter is found by the
    // LUID the system gives (IDXGIFactory4::EnumAdapterByLuid), and with an
    // adapter given, D3D11CreateDevice requires D3D_DRIVER_TYPE_UNKNOWN.
    Com<IDXGIFactory4> factory;
    if (FAILED(CreateDXGIFactory2(0, __uuidof(IDXGIFactory4), factory.Void()))) {
        return nullptr;
    }
    Com<IDXGIAdapter> adapter;
    if (FAILED(factory->EnumAdapterByLuid(render, __uuidof(IDXGIAdapter), adapter.Void()))) {
        return nullptr;
    }
    // No context is asked for: the worker never draws or copies.
    Com<ID3D11Device> device;
    if (FAILED(D3D11CreateDevice(adapter.Get(), D3D_DRIVER_TYPE_UNKNOWN, nullptr, 0, nullptr, 0,
                                 D3D11_SDK_VERSION, device.Out(), nullptr, nullptr))) {
        return nullptr;
    }
    Com<IDXGIDevice> dxgi;
    if (FAILED(device->QueryInterface(__uuidof(IDXGIDevice), dxgi.Void()))) {
        return nullptr;
    }
    IDARG_IN_SWAPCHAINSETDEVICE set = {};
    set.pDevice = dxgi.Get();
    // The reference page gives an NTSTATUS; FAILED reads its sign the same way.
    if (FAILED(IddCxSwapChainSetDevice(swapchain, &set))) {
        return nullptr;
    }
    try {
        std::unique_ptr<Frames> frames(new Frames(swapchain, next_surface));
        frames->device_ = device.Detach();
        // Started last, once the object is whole; if it cannot start, the
        // object goes without having touched the swapchain.
        frames->thread_ = std::thread(&Frames::Run, frames.get());
        return frames;
    } catch (const std::exception&) {
        return nullptr;
    }
}

Frames::Frames(IDDCX_SWAPCHAIN swapchain, HANDLE next_surface)
    : swapchain_(swapchain), next_surface_(next_surface), device_(nullptr) {}

Frames::~Frames() {
    stop_.store(true);
    if (thread_.joinable()) {
        thread_.join();
    }
    // Only now: the swapchain the device was given is deleted by then.
    if (device_ != nullptr) {
        device_->Release();
    }
}

void Frames::Orphan(std::unique_ptr<Frames> frames) {
    frames->delete_.store(false);
    frames.reset();
}

void Frames::Run() {
    while (!stop_.load()) {
        IDARG_OUT_RELEASEANDACQUIREBUFFER buffer = {};
        const HRESULT acquired = IddCxSwapChainReleaseAndAcquireBuffer(swapchain_, &buffer);
        if (acquired == E_PENDING) {
            // No picture yet. The event is signalled when one is ready; the
            // timeout only bounds how long a stop request goes unseen.
            const DWORD waited = WaitForSingleObject(next_surface_, kWaitMs);
            if (waited == WAIT_OBJECT_0 || waited == WAIT_TIMEOUT) {
                continue;
            }
            break;
        }
        if (FAILED(acquired)) {
            // Any other failure: the swapchain is of no more use.
            break;
        }
        // The driver holds a reference to the picture; it is let go at once,
        // as nothing reads it here.
        if (buffer.MetaData.pSurface != nullptr) {
            buffer.MetaData.pSurface->Release();
        }
        // Without this the display's desktop stops updating, and the next
        // acquire would be invalid (IddCxSwapChainFinishedProcessingFrame).
        if (FAILED(IddCxSwapChainFinishedProcessingFrame(swapchain_))) {
            break;
        }
    }
    // Deleting a swapchain twice is a fatal error for the driver
    // (WdfObjectDelete); StopAll makes sure that no worker is still running
    // when the system deletes its swapchain itself.
    if (delete_.load()) {
        WdfObjectDelete(swapchain_);
    }
}

}  // namespace vitral
