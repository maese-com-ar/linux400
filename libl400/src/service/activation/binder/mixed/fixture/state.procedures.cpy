*> Generated paragraphs; main flow must return before this COPY.
MSTATE-CHECK.
    MOVE 0 TO MSTATE-STATUS
    IF MSTATE-SCHEMA NOT = MSTATE-EXPECTED-SCHEMA
        MOVE 5 TO MSTATE-STATUS
    END-IF.
MSTATE-INIT.
    MOVE LOW-VALUES TO MSTATE-RECORD
    MOVE MSTATE-EXPECTED-SCHEMA TO MSTATE-SCHEMA
    MOVE 0 TO MSTATE-STATUS MSTATE-LENGTH
    MOVE LOW-VALUES TO MSTATE-VALUE.
MSTATE-GET-COUNT.
    PERFORM MSTATE-CHECK
    IF MSTATE-STATUS = 0
        COMPUTE MSTATE-LENGTH =
            FUNCTION ORD(MSTATE-F-COUNT-LEN-LO) - 1 +
            256 * (FUNCTION ORD(MSTATE-F-COUNT-LEN-HI) - 1)
        END-COMPUTE
        IF MSTATE-LENGTH > MSTATE-F-COUNT-WIDTH
            MOVE 5 TO MSTATE-STATUS
        ELSE
            PERFORM VARYING MSTATE-INDEX FROM 1 BY 1
                UNTIL MSTATE-INDEX > MSTATE-F-COUNT-WIDTH
                    OR MSTATE-STATUS NOT = 0
                COMPUTE MSTATE-OCTET =
                    FUNCTION ORD(MSTATE-F-COUNT-TEXT(MSTATE-INDEX:1)) - 1
                END-COMPUTE
                IF MSTATE-INDEX <= MSTATE-LENGTH
                    IF MSTATE-OCTET < 32 OR MSTATE-OCTET > 126
                        MOVE 5 TO MSTATE-STATUS
                    END-IF
                ELSE
                    IF MSTATE-OCTET NOT = 0
                        MOVE 5 TO MSTATE-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF MSTATE-STATUS = 0
                MOVE LOW-VALUES TO MSTATE-VALUE
                IF MSTATE-LENGTH > 0
                    MOVE MSTATE-F-COUNT-TEXT(1:MSTATE-LENGTH)
                        TO MSTATE-VALUE(1:MSTATE-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
MSTATE-SET-COUNT.
    PERFORM MSTATE-CHECK
    IF MSTATE-STATUS = 0
        IF MSTATE-LENGTH > MSTATE-F-COUNT-WIDTH
            MOVE 4 TO MSTATE-STATUS
        ELSE
            PERFORM VARYING MSTATE-INDEX FROM 1 BY 1
                UNTIL MSTATE-INDEX > MSTATE-LENGTH
                    OR MSTATE-STATUS NOT = 0
                COMPUTE MSTATE-OCTET =
                    FUNCTION ORD(MSTATE-VALUE(MSTATE-INDEX:1)) - 1
                END-COMPUTE
                IF MSTATE-OCTET < 32 OR MSTATE-OCTET > 126
                    MOVE 5 TO MSTATE-STATUS
                END-IF
            END-PERFORM
            IF MSTATE-STATUS = 0
                MOVE LOW-VALUES TO MSTATE-F-COUNT-TEXT
                IF MSTATE-LENGTH > 0
                    MOVE MSTATE-VALUE(1:MSTATE-LENGTH)
                        TO MSTATE-F-COUNT-TEXT(1:MSTATE-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(MSTATE-LENGTH, 256) + 1)
                    TO MSTATE-F-COUNT-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(MSTATE-LENGTH / 256) + 1)
                    TO MSTATE-F-COUNT-LEN-HI
            END-IF
        END-IF
    END-IF.
