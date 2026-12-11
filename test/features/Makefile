# Builds priv/features_nif.so from a C and a C++ source; see examples/c_nif/Makefile.
ifndef MIX_APP_PATH
$(error run through Mix (elixir_make sets MIX_APP_PATH))
endif

PRIV = $(MIX_APP_PATH)/priv
OBJ = $(MIX_APP_PATH)/obj
NIF = $(PRIV)/features_nif.so

FLAGS = -O2 -Wall -Wextra -fPIC -I"$(ERTS_INCLUDE_DIR)"
ifeq ($(shell uname -s),Darwin)
	LDFLAGS += -dynamiclib -undefined dynamic_lookup
else
	LDFLAGS += -shared
endif

all: $(NIF)

$(NIF): c_src/features_nif.c c_src/risky.cc
	@mkdir -p $(PRIV) $(OBJ)
	$(CC) $(FLAGS) -std=c11 -c -o $(OBJ)/features_nif.o c_src/features_nif.c
	$(CXX) $(FLAGS) -std=c++17 -c -o $(OBJ)/risky.o c_src/risky.cc
	$(CXX) $(LDFLAGS) -o $@ $(OBJ)/features_nif.o $(OBJ)/risky.o

clean:
	rm -f $(NIF)

.PHONY: all clean
