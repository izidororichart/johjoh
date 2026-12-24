/*
 * Compiles one HLSL entry point with Microsoft's d3dcompiler_47.dll, the
 * library behind fxc.exe, at the same setting GPUI's build script uses (/O3).
 * Runs under Wine. See tools/cross-windows.ps1.
 *
 *   shaderc.exe shaders.hlsl quad_vertex vs_4_1 out.bin
 */
#include <d3dcompiler.h>
#include <stdio.h>
#include <windows.h>

typedef HRESULT(WINAPI *compile_file)(LPCWSTR, const D3D_SHADER_MACRO *, ID3DInclude *, LPCSTR,
                                      LPCSTR, UINT, UINT, ID3DBlob **, ID3DBlob **);

static int write_blob(const char *path, ID3DBlob *blob) {
    const size_t size = blob->lpVtbl->GetBufferSize(blob);
    FILE *file = fopen(path, "wb");
    if (file == NULL) {
        fprintf(stderr, "can't write %s\n", path);
        return 1;
    }
    const size_t written = fwrite(blob->lpVtbl->GetBufferPointer(blob), 1, size, file);
    if (fclose(file) != 0 || written != size) {
        fprintf(stderr, "can't write all of %s\n", path);
        return 1;
    }
    return 0;
}

int main(int argc, char **argv) {
    if (argc != 5) {
        fprintf(stderr, "usage: shaderc FILE ENTRY TARGET OUT\n");
        return 2;
    }
    wchar_t source[MAX_PATH];
    if (MultiByteToWideChar(CP_UTF8, 0, argv[1], -1, source, MAX_PATH) == 0) {
        fprintf(stderr, "the path is too long: %s\n", argv[1]);
        return 2;
    }
    HMODULE library = LoadLibraryA("d3dcompiler_47.dll");
    if (library == NULL) {
        fprintf(stderr, "no d3dcompiler_47.dll\n");
        return 1;
    }
    /* Through void *: a plain cast between function types is a warning. */
    const compile_file compile = (compile_file)(void *)GetProcAddress(library, "D3DCompileFromFile");
    if (compile == NULL) {
        fprintf(stderr, "d3dcompiler_47.dll has no D3DCompileFromFile\n");
        return 1;
    }

    ID3DBlob *code = NULL;
    ID3DBlob *errors = NULL;
    const HRESULT result = compile(source, NULL, D3D_COMPILE_STANDARD_FILE_INCLUDE, argv[2],
                                   argv[3], D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, &code, &errors);
    int status = 1;
    if (SUCCEEDED(result) && code != NULL) {
        status = write_blob(argv[4], code);
    } else {
        fprintf(stderr, "%s: error 0x%08lx\n%s\n", argv[2], (unsigned long)result,
                errors != NULL ? (const char *)errors->lpVtbl->GetBufferPointer(errors) : "");
    }
    if (errors != NULL) {
        errors->lpVtbl->Release(errors);
    }
    if (code != NULL) {
        code->lpVtbl->Release(code);
    }
    return status;
}
