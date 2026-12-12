// SPDX-License-Identifier: AGPL-3.0-only
// The driver's entry: its device, the adapter it gives the system, and what
// programs ask through its device interface (control.h).

#include "driver.h"

#include <cstring>

using namespace vitral;

namespace {

// What the device holds: whether its adapter was asked for already, as the
// device may enter its working state more than once.
struct VitralDeviceContext {
    bool adapter_asked;
};

}  // namespace

WDF_DECLARE_CONTEXT_TYPE(VitralDeviceContext);

namespace {

// How the adapter describes itself; the system reads these while it starts.
IDDCX_ENDPOINT_VERSION kVersion = {sizeof(IDDCX_ENDPOINT_VERSION), kProtocol, 0, 0, 0};

void AskForAdapter(WDFDEVICE device) {
    // Fields in the order the structures declare them. No flags, and no
    // display bandwidth limit: every mode then needs none (TargetMode).
    IDDCX_ADAPTER_CAPS caps = {};
    caps.Size = sizeof(caps);
    caps.MaxMonitorsSupported = kConnectors;
    caps.EndPointDiagnostics.Size = sizeof(caps.EndPointDiagnostics);
    caps.EndPointDiagnostics.TransmissionType = IDDCX_TRANSMISSION_TYPE_WIRED_OTHER;
    caps.EndPointDiagnostics.pEndPointFriendlyName = L"Vitral display adapter";
    caps.EndPointDiagnostics.pEndPointModelName = L"Vitral display";
    caps.EndPointDiagnostics.pEndPointManufacturerName = L"Vitral";
    caps.EndPointDiagnostics.pHardwareVersion = &kVersion;
    caps.EndPointDiagnostics.pFirmwareVersion = &kVersion;
    caps.EndPointDiagnostics.GammaSupport = IDDCX_FEATURE_IMPLEMENTATION_NONE;

    IDARG_IN_ADAPTER_INIT init = {};
    init.WdfDevice = device;
    init.pCaps = &caps;
    IDARG_OUT_ADAPTER_INIT out = {};
    // The adapter is ready once VitralAdapterInitFinished says so.
    IddCxAdapterInitAsync(&init, &out);
}

void DeviceCleanUp(WDFOBJECT object) {
    UNREFERENCED_PARAMETER(object);
    Forget();
}

// The request's input of type T, copied: with buffered requests, input and
// output share one buffer, so the input is read before any output is written.
template <typename T>
NTSTATUS Input(WDFREQUEST request, T& value) {
    void* buffer = nullptr;
    const NTSTATUS status = WdfRequestRetrieveInputBuffer(request, sizeof(T), &buffer, nullptr);
    if (NT_SUCCESS(status)) {
        std::memcpy(&value, buffer, sizeof(T));
    }
    return status;
}

template <typename T>
NTSTATUS Output(WDFREQUEST request, const T& value, size_t& written) {
    void* buffer = nullptr;
    const NTSTATUS status = WdfRequestRetrieveOutputBuffer(request, sizeof(T), &buffer, nullptr);
    if (NT_SUCCESS(status)) {
        std::memcpy(buffer, &value, sizeof(T));
        written = sizeof(T);
    }
    return status;
}

NTSTATUS Answer(WDFREQUEST request, ULONG code, size_t& written) {
    switch (code) {
    case kIoctlProtocol:
        return Output(request, kProtocol, written);
    case kIoctlAdd: {
        AddDisplay wanted = {};
        NTSTATUS status = Input(request, wanted);
        if (!NT_SUCCESS(status)) {
            return status;
        }
        AddedDisplay added = {};
        status = Add(wanted, added);
        return NT_SUCCESS(status) ? Output(request, added, written) : status;
    }
    case kIoctlRemove: {
        GUID id = {};
        const NTSTATUS status = Input(request, id);
        return NT_SUCCESS(status) ? Remove(id) : status;
    }
    case kIoctlRemoveAll:
        RemoveAll();
        return STATUS_SUCCESS;
    case kIoctlRenderAdapter: {
        LUID render = {};
        const NTSTATUS status = Input(request, render);
        return NT_SUCCESS(status) ? SetRenderAdapter(render) : status;
    }
    default:
        return STATUS_INVALID_DEVICE_REQUEST;
    }
}

}  // namespace

extern "C" DRIVER_INITIALIZE DriverEntry;

_Use_decl_annotations_
extern "C" NTSTATUS DriverEntry(PDRIVER_OBJECT driver, PUNICODE_STRING registry) {
    WDF_DRIVER_CONFIG config;
    WDF_DRIVER_CONFIG_INIT(&config, VitralDeviceAdd);
    return WdfDriverCreate(driver, registry, WDF_NO_OBJECT_ATTRIBUTES, &config, WDF_NO_HANDLE);
}

_Use_decl_annotations_
NTSTATUS VitralDeviceAdd(WDFDRIVER driver, PWDFDEVICE_INIT init) {
    UNREFERENCED_PARAMETER(driver);

    WDF_PNPPOWER_EVENT_CALLBACKS power;
    WDF_PNPPOWER_EVENT_CALLBACKS_INIT(&power);
    power.EvtDeviceD0Entry = VitralDeviceD0Entry;
    power.EvtDeviceD0Exit = VitralDeviceD0Exit;
    WdfDeviceInitSetPnpPowerEventCallbacks(init, &power);

    IDD_CX_CLIENT_CONFIG config;
    IDD_CX_CLIENT_CONFIG_INIT(&config);
    config.EvtIddCxDeviceIoControl = VitralDeviceIoControl;
    config.EvtIddCxAdapterInitFinished = VitralAdapterInitFinished;
    config.EvtIddCxAdapterCommitModes = VitralAdapterCommitModes;
    config.EvtIddCxParseMonitorDescription = VitralParseMonitorDescription;
    config.EvtIddCxMonitorGetDefaultDescriptionModes = VitralMonitorGetDefaultDescriptionModes;
    config.EvtIddCxMonitorQueryTargetModes = VitralMonitorQueryTargetModes;
    config.EvtIddCxMonitorAssignSwapChain = VitralMonitorAssignSwapChain;
    config.EvtIddCxMonitorUnassignSwapChain = VitralMonitorUnassignSwapChain;
    NTSTATUS status = IddCxDeviceInitConfig(init, &config);
    if (!NT_SUCCESS(status)) {
        return status;
    }

    WDF_OBJECT_ATTRIBUTES attributes;
    WDF_OBJECT_ATTRIBUTES_INIT_CONTEXT_TYPE(&attributes, VitralDeviceContext);
    attributes.EvtCleanupCallback = DeviceCleanUp;
    WDFDEVICE device = nullptr;
    status = WdfDeviceCreate(&init, &attributes, &device);
    if (!NT_SUCCESS(status)) {
        return status;
    }
    WdfObjectGet_VitralDeviceContext(device)->adapter_asked = false;
    status = WdfDeviceCreateDeviceInterface(device, &kInterface, nullptr);
    if (!NT_SUCCESS(status)) {
        return status;
    }
    return IddCxDeviceInitialize(device);
}

_Use_decl_annotations_
NTSTATUS VitralDeviceD0Entry(WDFDEVICE device, WDF_POWER_DEVICE_STATE previous) {
    UNREFERENCED_PARAMETER(previous);
    VitralDeviceContext* context = WdfObjectGet_VitralDeviceContext(device);
    if (!context->adapter_asked) {
        context->adapter_asked = true;
        AskForAdapter(device);
    }
    return STATUS_SUCCESS;
}

_Use_decl_annotations_
NTSTATUS VitralDeviceD0Exit(WDFDEVICE device, WDF_POWER_DEVICE_STATE target) {
    UNREFERENCED_PARAMETER(device);
    // Leaving for good (removed or stopped): no unassign comes for the
    // displays still there, and the system deletes the adapter's monitors,
    // and their swapchains with them, once this returns. Each worker is
    // stopped first, deleting its swapchain while that is still the driver's.
    if (target == WdfPowerDeviceD3Final) {
        StopAll();
    }
    return STATUS_SUCCESS;
}

_Use_decl_annotations_
NTSTATUS VitralAdapterInitFinished(IDDCX_ADAPTER adapter, const IDARG_IN_ADAPTER_INIT_FINISHED* in) {
    if (NT_SUCCESS(in->AdapterInitStatus)) {
        AdapterReady(adapter);
    }
    return STATUS_SUCCESS;
}

_Use_decl_annotations_
NTSTATUS VitralAdapterCommitModes(IDDCX_ADAPTER adapter, const IDARG_IN_COMMITMODES* in) {
    UNREFERENCED_PARAMETER(adapter);
    UNREFERENCED_PARAMETER(in);
    // Nothing to set up: the displays have no hardware behind them.
    return STATUS_SUCCESS;
}

_Use_decl_annotations_
VOID VitralDeviceIoControl(WDFDEVICE device, WDFREQUEST request, size_t output_length,
                           size_t input_length, ULONG code) {
    UNREFERENCED_PARAMETER(device);
    UNREFERENCED_PARAMETER(output_length);
    UNREFERENCED_PARAMETER(input_length);
    size_t written = 0;
    const NTSTATUS status = Answer(request, code, written);
    WdfRequestCompleteWithInformation(request, status, written);
}
