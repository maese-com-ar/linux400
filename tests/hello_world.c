#include <stdio.h>

extern void init();

int main() {
    printf("Hello World from Linux/400 (C/400)\n");
    init(); // Call the L400 runtime
    return 0;
}
